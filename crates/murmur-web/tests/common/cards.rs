//! What the cards of the page are about: dialogs, takeovers, and a
//! lead that is away.

use murmur_core::Label;
use murmur_proto::{
    Ask, Choice, Closed, Dialog, DialogReply, EntryId, Event, Facts, Failure, Holder, Holding,
    Item, Leading, Offer, Permission, Request, Role, RoleFacts, RoleRequest, Roles, Status,
};

use super::{
    World,
    data::{MINUTE, event, id, label, now},
};

fn choice(header: &str, text: &str, several: bool, options: &[(&str, &str)]) -> Choice {
    let options = options.iter().map(|(label, description)| Offer {
        label: (*label).into(),
        description: (*description).into(),
    });
    Choice {
        text: text.into(),
        header: header.into(),
        options: options.collect(),
        several,
    }
}

fn dialog(n: u64, author: (u8, &str), from: &str, minutes: u64, ask: Ask) -> Item {
    let from = label(from);
    event(n, author, minutes, Event::Dialog(Dialog { from, ask }))
}

/// Four questions: long ones, several choices, and one without any.
pub fn questions() -> Item {
    let all = vec![
        choice(
            "Database",
            "Which database should the new service use?",
            false,
            &[
                (
                    "SQLite",
                    "One file on the same machine. Nothing to install, and enough for a few hundred visitors a day.",
                ),
                (
                    "PostgreSQL",
                    "A server of its own. More work now, but several machines can use it at once and it grows with you.",
                ),
            ],
        ),
        choice(
            "Sign-in",
            "How may people sign in? Whatever you choose, accounts that exist now keep working, and people are asked to choose again the next time they open the page.",
            true,
            &[
                ("With a link by e-mail", "No password to remember."),
                ("With a password", ""),
                (
                    "With an account they already have at a very large company whose name does not fit on one line of a phone",
                    "Fewer steps for them, but that company learns who uses your service and when.",
                ),
            ],
        ),
        choice(
            "Old data",
            "The old service has 1,204 entries nobody opened since 2024. What should happen to them?",
            false,
            &[
                ("Take them along", "Nothing is lost."),
                ("Leave them behind", "They stay in the backup <b>only</b>."),
            ],
        ),
        choice("Name", "What should the service be called?", false, &[]),
    ];
    dialog(501, (3, "laptop"), "docs", 4, Ask::Questions(all))
}

pub fn permission(n: u64, detail: String, is_cut: bool) -> Item {
    let tool = "Bash".into();
    let ask = Ask::Permission(Permission {
        tool,
        detail,
        is_cut,
    });
    dialog(n, (2, "build-box"), "nightly", 2, ask)
}

const COMMAND: &str = "cargo build --release --target x86_64-unknown-linux-gnu --features bundled \\\n  && rsync -az --delete target/release/ build-box:/srv/releases/2026-12-28/ \\\n  && ssh build-box 'systemctl --user restart releases.service'";

pub fn takeover(status: &mut Status, role: Role, is_page: bool) {
    status.role_requests.push(RoleRequest {
        id: EntryId {
            author: id(3),
            sequence: 600 + status.role_requests.len() as u64,
        },
        role,
        from: label("laptop"),
        holder: label("station"),
        to: label("laptop"),
        at: now() - 2 * MINUTE,
        holder_accepted: false,
        receiver_accepted: false,
        is_side: true,
        is_page,
        holder_away: false,
    });
}

/// station is main and home, and laptop may start a Claude.
pub fn roles(status: &mut Status) {
    let holder = |machine| Holder {
        machine: label(machine),
        is_chosen: false,
        state: Holding::Here,
        standing_in: None,
    };
    status.roles = Roles {
        tells_starts: false,
        lead_change: None,
        main: Some(holder("station")),
        page_url: Some("http://station.example.ts.net:47801/".into()),
        order: vec![label("laptop"), label("build-box"), label("studio")],
        lead_on: Some(holder("station")),
        leading: Leading::Here,
        ended: Vec::new(),
    };
    for machine in &mut status.machines {
        let name = machine.name.to_string();
        let roles = RoleFacts {
            able: true,
            serving: machine.is_this,
            start_allowed: name == "laptop",
            asks_permission: true,
            ..RoleFacts::default()
        };
        // build-box has an old version.
        let facts = machine.facts.get_or_insert_with(Facts::default);
        facts.version = "0.3.0".into();
        facts.roles = (name != "build-box").then_some(roles);
    }
}

pub fn away(status: &mut Status, failure: Option<Failure>) {
    roles(status);
    status.roles.leading = Leading::Away {
        missing: None,
        agent: "design@studio".parse().unwrap(),
        since: now() - 7 * MINUTE,
        restartable: false,
        failure,
    };
}

fn close(world: &mut World, how: Closed) {
    for item in std::mem::take(&mut world.status.dialogs) {
        let closed = Event::DialogClosed {
            dialog: item.id,
            how,
        };
        let entry = event(700 + item.id.sequence, (3, "laptop"), 0, closed);
        world.history.insert(0, entry);
    }
}

/// For the preview. Returns whether there is such a command.
pub fn play(command: &str, world: &mut World) -> bool {
    let status = &mut world.status;
    match command {
        "questions" => status.dialogs.push(questions()),
        "permission" => status.dialogs.push(permission(502, COMMAND.into(), false)),
        "cut" => {
            let long = format!(
                "python3 - <<'END'\n{}",
                "print('step')  # \u{202e}txt.exe\n".repeat(40)
            );
            status.dialogs.push(permission(503, long, true));
        }
        "terminal" => close(world, Closed::Terminal),
        "roles" => roles(status),
        "quiet" => status.approvals.clear(),
        "takeover" => takeover(status, Role::Main, true),
        "side" => takeover(status, Role::Lead, false),
        "ended" => status.role_requests.clear(),
        "away" => away(status, None),
        "failed" => away(
            status,
            Some(Failure {
                code: "start.not_logged_in".into(),
                message: "Claude Code is not logged in".into(),
                why: "murmur cannot log in for you".into(),
                fix: "run `claude` on that machine and log in".into(),
            }),
        ),
        "nowhere" => {
            for machine in &mut status.machines {
                if let Some(roles) = machine
                    .facts
                    .as_mut()
                    .and_then(|facts| facts.roles.as_mut())
                {
                    roles.start_allowed = false;
                }
            }
        }
        "replaced" => {
            if let Some(main) = &mut status.roles.main {
                main.machine = label("studio");
                main.state = Holding::Replaced;
                main.standing_in = Some(label("station"));
            }
        }
        _ => return false,
    }
    true
}

/// What the daemon does with an answer.
pub fn answer(request: &Request, status: &mut Status) {
    let start = |status: &mut Status, machine: &Label| {
        let machine = machine.clone();
        status.roles.leading = Leading::Starting { machine };
    };
    match request {
        Request::AnswerDialog { dialog, reply } => {
            if let DialogReply::Picks(picks) = reply {
                assert!(picks.iter().all(|pick| pick.options.is_sorted()));
            }
            status.dialogs.retain(|item| item.id != *dialog);
        }
        Request::AskRole { role, .. } => takeover(status, *role, true),
        Request::AnswerRole { id, allow: true } => {
            for one in status.role_requests.iter_mut().filter(|one| one.id == *id) {
                (one.holder_accepted, one.receiver_accepted) = (true, true);
            }
        }
        Request::AnswerRole { id, .. } | Request::CancelRole { id } => {
            status.role_requests.retain(|one| one.id != *id);
        }
        Request::SetMainOrder { order } => status.roles.order = order.clone(),
        Request::StartLead { machine, .. } => start(status, machine),
        Request::WaitForLead => {
            if let Leading::Away { agent, .. } = &status.roles.leading {
                let agent = agent.clone();
                status.roles.leading = Leading::Waiting { agent };
            }
        }
        Request::AllowStart { allowed } => {
            status.roles.tells_starts = false;
            let own = status.machines.iter_mut().filter(|machine| machine.is_this);
            for roles in own.filter_map(|own| own.facts.as_mut()?.roles.as_mut()) {
                roles.start_allowed = *allowed;
            }
        }
        _ => {}
    }
}
