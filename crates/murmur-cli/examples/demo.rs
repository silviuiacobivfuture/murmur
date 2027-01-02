//! Shows the real command line against a made-up room, for looking at the
//! layouts: `cargo run -p murmur-cli --example demo -- status`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(unix)]
#[path = "../tests/common/mod.rs"]
mod common;

#[cfg(unix)]
#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    demo::run().await.into()
}

#[cfg(not(unix))]
fn main() {}

#[cfg(unix)]
mod demo {
    use std::sync::Arc;

    use murmur_cli::{Env, run_with};
    use murmur_client::{Lines, Listener};
    use murmur_core::Timestamp;
    use murmur_proto::{
        Activity, DefaultsAsk, Delivery, Direction, EntryId, Event, Holder, Holding, Item, Moving,
        Reply, Request, Role, RoleRequest, Status, Transfer,
    };

    use super::common::{self, World, daemon, file, item, message, status};

    fn now() -> u64 {
        let time = std::time::UNIX_EPOCH.elapsed().unwrap();
        u64::try_from(time.as_millis()).unwrap()
    }

    fn data() -> (Status, Vec<Item>) {
        let mut state = status();
        state.lead = Some("notes@desk".parse().unwrap());
        state.web = Some("https://desk.example.ts.net:47801".into());
        state.phones = vec![common::label("pixel")];
        state.machines[1].online = true;
        let holder = Holder {
            machine: common::label("desk"),
            is_chosen: true,
            state: Holding::Here,
            standing_in: None,
        };
        state.roles.main = Some(holder.clone());
        state.roles.lead_on = Some(holder);
        state.roles.order = vec![common::label("laptop")];
        state.role_requests = vec![RoleRequest {
            id: EntryId {
                author: common::LAPTOP,
                sequence: 5,
            },
            role: Role::Main,
            from: common::label("laptop"),
            holder: common::label("desk"),
            to: common::label("laptop"),
            at: now() - 90_000,
            holder_accepted: false,
            receiver_accepted: true,
            is_side: true,
            is_page: true,
            holder_away: false,
        }];
        let text = "Two tests fail on the laptop:\n\n    parser::empty\n    parser::nested\n\n\
                    I think the lexer drops the last token when the input has no final \
                    newline, because the loop ends before it is flushed. Shall I fix it?";
        state.approvals = vec![message(9, text)];
        state.transfers = vec![Transfer {
            picture: None,
            set: None,
            cancelled: false,
            why: None,
            id: 1,
            direction: Direction::Receiving,
            what: Moving::File,
            machine: common::label("laptop"),
            name: "recording of the failing test.webm".into(),
            done: 45_000_000,
            total: 100_000_000,
            failed: false,
        }];
        for machine in &mut state.machines {
            for agent in &mut machine.agents {
                agent.since = now() - 190_000;
            }
        }
        let mut done = message(6, "Finished the refactoring.");
        done.state = Some(Delivery::Delivered);
        let mut items = vec![
            message(9, text),
            item(
                8,
                Event::ClipFiles(vec![file(0xc1, "screenshot 1.png")]),
                None,
            ),
            item(7, Event::ClipText("cargo test --workspace\n".into()), None),
            done,
            item(
                2,
                Event::MachineJoined {
                    machine: common::DESK,
                    name: common::label("desk"),
                },
                None,
            ),
        ];
        for item in &mut items {
            item.timestamp = Timestamp {
                millis: now() - (10 - item.id.sequence) * 240_000,
                counter: 0,
            };
        }
        (state, items)
    }

    pub async fn run() -> u8 {
        let world = World::new();
        let real = Env::real();
        let mut env = Env {
            socket: world.env.socket.clone(),
            system: world.env.system,
            service: world.env.service,
            tailnet: world.env.tailnet,
            sudo: world.env.sudo,
            port: 0,
            data: world.env.data,
            inside_claude: false,
            typed_in: None,
            ..real
        };
        if std::env::var_os("DEMO_NO_DAEMON").is_none() {
            let listener = Listener::bind(&env.socket).await.unwrap();
            tokio::spawn(serve(listener));
        }
        run_with(std::env::args_os(), Vec::new(), &mut env).await
    }

    async fn serve(mut listener: Listener) {
        let (state, items) = data();
        let state = Arc::new(state);
        let fresh = std::env::var_os("DEMO_FRESH").is_some();
        let enrolled = Arc::new(std::sync::atomic::AtomicBool::new(!fresh));
        loop {
            let mut lines = Lines::new(listener.accept().await.unwrap());
            let (state, items) = (Arc::clone(&state), items.clone());
            let enrolled = Arc::clone(&enrolled);
            tokio::spawn(async move {
                let mut reads = daemon((*state).clone(), items);
                let mut locked = std::env::var_os("DEMO_PIN").is_some();
                while let Ok(Some(request)) = lines.read::<Request>().await {
                    use std::sync::atomic::Ordering::Relaxed;
                    let reply = match &request {
                        Request::Unlock { pin } if pin.0 == "2468" => {
                            locked = false;
                            Reply::Done
                        }
                        Request::Unlock { .. } => common::refuse("pin.wrong"),
                        Request::Send { .. } if locked => common::refuse("control.locked"),
                        Request::Send { text, .. } => {
                            eprintln!("demo daemon received {text:?}");
                            Reply::Sent { messages: vec![] }
                        }
                        Request::Status if !enrolled.load(Relaxed) => {
                            Reply::Status(common::empty())
                        }
                        Request::CreateRoom { .. } | Request::Join { .. } => {
                            enrolled.store(true, Relaxed);
                            Reply::Done
                        }
                        Request::FindRooms => Reply::Rooms {
                            rooms: Vec::new(),
                            silent: Vec::new(),
                        },
                        Request::Defaults(DefaultsAsk::Show) => Reply::Defaults {
                            password: true,
                            pin: false,
                        },
                        Request::PairPhone => Reply::PairCode {
                            url: "https://desk.example.ts.net:47801/pair#k3Jx9QpLm2Zt".into(),
                            expires: now() + 300_500,
                        },
                        Request::Subscribe => {
                            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                            Reply::Activity(Activity::StatusChanged)
                        }
                        other => reads(other),
                    };
                    lines.write(&reply).await.unwrap();
                }
            });
        }
    }
}
