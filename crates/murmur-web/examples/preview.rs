//! Serves the page against a fake daemon, to work on its design. Prints a
//! pairing link, then reads commands such as `approval` or `pause`. `load <file>`
//! shows a status and history from a file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../tests/common/mod.rs"]
mod common;

use common::data;
use murmur_proto::{Activity, AgentStatus, Failure, NearPhone, PhoneState, PhoneSystem, Reach};
use tokio::io::{AsyncBufReadExt, BufReader};

fn main() {
    // It starts itself again to look into files, as the real program does.
    let arguments: Vec<_> = std::env::args().collect();
    if let Some(code) = murmur_view::child::run(&arguments) {
        std::process::exit(code.into());
    }
    serve();
}

#[tokio::main(flavor = "current_thread")]
async fn serve() {
    let port = std::env::args()
        .nth(1)
        .map_or(0, |port| port.parse().unwrap());
    let mut setup = common::setup(port).await;
    println!("{}", setup.server.pair_phone().unwrap().url);
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await.unwrap() {
        let mut activity = Activity::StatusChanged;
        let world = setup.daemon.world.clone();
        match line.as_str() {
            "pause" => setup.daemon.pause().await,
            "resume" => setup.daemon.resume().await,
            "code" => println!("{}", setup.server.pair_phone().unwrap().url),
            "revoke" => {
                for phone in setup.phones.list() {
                    setup.phones.revoke(&phone.name).unwrap();
                }
            }
            "asked" => println!("{:?}", setup.daemon.asked()),
            "rename-agent" => {
                let agent = &mut world.lock().unwrap().status.machines[0].agents[0];
                agent.name = data::label("error-codes");
                agent.title = "Error codes <b>\u{202e}audit".into();
            }
            "rename-machine" => {
                world.lock().unwrap().status.machines[0].name = data::label("desk");
            }
            "studio-back" => {
                let machine = &mut world.lock().unwrap().status.machines[3];
                machine.online = true;
                machine.agents[0].status = AgentStatus::Idle;
            }
            "approval" => {
                let item = data::message(
                    77,
                    (2, "build-box", "nightly"),
                    (1, "api-review@station"),
                    0,
                    &"All twelve targets build. The Windows one needs a newer SDK.\n".repeat(14),
                );
                world.lock().unwrap().status.approvals.push(item.clone());
                activity = Activity::ApprovalNeeded(item);
            }
            "nobody" => {
                let status = &mut world.lock().unwrap().status;
                for machine in &mut status.machines {
                    machine.agents.clear();
                }
                status.settings = murmur_proto::RoomSettings::default();
            }
            "unsure" => world.lock().unwrap().router.unsure = true,
            "shared" => common::people::share(&mut world.lock().unwrap()),
            "own" => common::own::calm(&mut world.lock().unwrap().status),
            "own-worries" => {
                let at = data::now() + 20 * 60 * 60 * 1000;
                common::own::worries(&mut world.lock().unwrap().status, at);
            }
            "managed" => common::managed::managed(&mut world.lock().unwrap().status),
            "outdated" => {
                let changes = &mut world.lock().unwrap().status.changes;
                changes[0].outcome.as_mut().unwrap().seen = "other".into();
            }
            "office-pin" => {
                let office = &mut world.lock().unwrap().elsewhere[0].1;
                office.pin = Some("2222".into());
                office.status.pin_set = true;
            }
            "leave-office" => {
                world.lock().unwrap().elsewhere.clear();
                setup.daemon.pause().await;
                setup.daemon.resume().await;
            }
            cards if common::cards::play(cards, &mut world.lock().unwrap()) => {
                setup.daemon.tell(Activity::HistoryChanged);
            }
            "twins" => {
                common::twins::twins(&mut world.lock().unwrap());
                activity = Activity::HistoryChanged;
            }
            chat if common::chat::play(chat, &mut world.lock().unwrap()) => {
                activity = Activity::HistoryChanged;
            }
            "steering" => common::steering::steering(&mut world.lock().unwrap().status),
            "work" => {
                let mut world = world.lock().unwrap();
                world.work = common::work::sample();
                world.history.extend(common::work::talks());
                world
                    .history
                    .sort_by_key(|item| std::cmp::Reverse(item.timestamp));
                activity = Activity::HistoryChanged;
            }
            "work-more" => {
                let lines = common::work::used("new", "Bash", "command: git diff", "+1 line");
                let said = common::work::said(murmur_proto::Actor::Agent, "", "One more thing.");
                let lines = lines.into_iter().chain([said]).collect();
                common::work::more(&mut world.lock().unwrap().work, lines);
            }
            refuse if refuse.starts_with("work-refuse ") => {
                let failure = common::work::refusal(&refuse[12..], "it was refused");
                world.lock().unwrap().work.refuse = Some(failure);
            }
            "work-answer" => world.lock().unwrap().work.refuse = None,
            "progress" => activity = Activity::Moved(common::chat::transfer(41_000_000)),
            warning if warning.starts_with("warn ") => {
                let status = &mut world.lock().unwrap().status;
                let failure = common::steering::warn(&warning[5..], status).unwrap();
                activity = Activity::Problem(failure);
            }
            "problem" => {
                activity = Activity::Problem(Failure {
                    code: "net.unreachable".into(),
                    message: "studio stopped answering".into(),
                    why: "it left the tailnet 5 hours ago".into(),
                    fix: "wake it, or run `murmur doctor` there".into(),
                });
            }
            "pin" => {
                let mut world = world.lock().unwrap();
                world.pin = Some("1234".into());
                world.status.pin_set = true;
            }
            "refuse" => {
                world.lock().unwrap().refuse = Some(Failure {
                    code: "engine.disk_full".into(),
                    message: "the disk is full".into(),
                    why: "0 bytes are free".into(),
                    fix: "free some space".into(),
                });
            }
            load if load.starts_with("load ") => {
                // A status and a history, as the daemon writes them.
                let text = std::fs::read_to_string(&load[5..]).unwrap();
                let (status, history) = serde_json::from_str(&text).unwrap();
                let mut world = world.lock().unwrap();
                (world.status, world.history) = (status, history);
            }
            // A phone of the Human that left the tailnet 9 hours ago, and one that is back.
            phone @ ("phone-away" | "phone-here") => {
                let now = data::now();
                let (state, since) = match phone {
                    "phone-away" => (PhoneState::Away, Some(now - 9 * 3_600_000)),
                    _ => (PhoneState::Idle, None),
                };
                world.lock().unwrap().status.reach = Some(Reach {
                    phones: Some(vec![NearPhone {
                        name: "pocket".into(),
                        system: PhoneSystem::Ios,
                        state,
                        since,
                    }]),
                    page: None,
                    at: now,
                });
            }
            "empty" => {
                let status = &mut world.lock().unwrap().status;
                status.machines.truncate(1);
                status.machines[0].agents.clear();
                status.settings = murmur_proto::RoomSettings::default();
                status.approvals.clear();
                status.transfers.clear();
            }
            "no-room" => {
                let status = &mut world.lock().unwrap().status;
                status.room = None;
                status.machines.clear();
            }
            stage if stage.starts_with("guide ") => {
                assert!(common::guided::play(
                    &stage[6..],
                    &mut world.lock().unwrap().status
                ));
            }
            "told" => {
                let mut world = world.lock().unwrap();
                let mut told =
                    common::starts::subagents::told(&world.status, "station", "api-review");
                told.reverse();
                world.history.splice(0..0, told);
                activity = Activity::HistoryChanged;
            }
            start
                if {
                    let world = &mut *world.lock().unwrap();
                    common::starts::play(start, &mut world.starting, &mut world.status)
                } => {}
            board if common::board::play(board, &mut world.lock().unwrap().status) => {}
            map if common::map::play(map, &mut world.lock().unwrap()) => {
                activity = Activity::HistoryChanged;
            }
            share if common::share::play(share, &mut world.lock().unwrap()) => {
                activity = Activity::HistoryChanged;
            }
            inbox if common::inbox::play(inbox, &mut world.lock().unwrap()) => {}
            other => eprintln!("unknown command {other}"),
        }
        setup.daemon.tell(activity);
    }
}
