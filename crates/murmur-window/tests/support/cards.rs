//! What the cards are about, as on the page: dialogs, a lead that is
//! away, and a device that signed in on the page.

use murmur_core::Label;
use murmur_proto::{
    Ask, Choice, Closed, Dialog, DialogReply, Event, Facts, Failure, Item, Leading, Offer, PageAsk,
    PageInfo, PageMachine, Permission, PhoneId, Request, RoleFacts, Roles, SignIn, Status,
};

use super::{
    State,
    data::{DESK, LAPTOP, MINUTE, busy, failure, item, now},
};

pub const COMMAND: &str = "cargo build --release --target x86_64-unknown-linux-gnu --features bundled \\\n  && rsync -az --delete target/release/ build-box:/srv/releases/2026-12-28/ \\\n  && ssh build-box 'systemctl --user restart releases.service'";

fn label(name: &str) -> Label {
    name.parse().unwrap()
}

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

/// Of the agent frontend on laptop.
pub fn dialog(n: u64, ask: Ask) -> Item {
    let from = label("frontend");
    let event = Event::Dialog(Dialog { from, ask });
    item(LAPTOP, "laptop", n, 2 * MINUTE, event)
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
                ("Leave them behind", "They stay in the backup only."),
            ],
        ),
        choice("Name", "What should the service be called?", false, &[]),
    ];
    dialog(501, Ask::Questions(all))
}

pub fn question() -> Item {
    let options = [("Blue", "As before"), ("Green", "")];
    let one = choice("Colour", "Which colour?", false, &options);
    dialog(504, Ask::Questions(vec![one]))
}

pub fn permission(n: u64, detail: &str, is_cut: bool) -> Item {
    let ask = Permission {
        tool: "Bash".into(),
        detail: detail.into(),
        is_cut,
    };
    dialog(n, Ask::Permission(ask))
}

/// Too long, and with a character that turns the text around.
pub fn trick() -> Item {
    let lines = "print('step')  # \u{202e}txt.exe\n".repeat(40);
    permission(503, &format!("python3 - <<'END'\n{lines}"), true)
}

/// A tablet on which somebody typed the password.
pub fn signed_in() -> SignIn {
    SignIn {
        at: now() - 2 * MINUTE,
        device: PhoneId([7; 16]),
        name: label("tablet"),
        from: "100.64.0.77".parse().unwrap(),
        machine: label("laptop"),
    }
}

/// desk serves the page, laptop could, and build-box is off.
fn page() -> PageInfo {
    let machines = ["desk", "laptop", "build-box"].map(|name| PageMachine {
        name: label(name),
        is_this: name == "desk",
        online: name != "build-box",
        url: Some(format!("http://{name}.tail1234.ts.net:47801/")),
        able: name != "build-box",
        never: false,
    });
    PageInfo {
        on: true,
        machine: Some(label("desk")),
        is_here: true,
        since: Some(now() - 9 * MINUTE),
        picked: None,
        machines: machines.into(),
        new: Vec::new(),
    }
}

/// Nothing waits. desk serves the page, and laptop may start a Claude.
pub fn quiet() -> State {
    let mut state = busy();
    state.status.approvals.clear();
    state.status.roles = Roles {
        page: Some(page()),
        leading: Leading::Here,
        ..Roles::default()
    };
    for machine in &mut state.status.machines {
        let roles = RoleFacts {
            able: true,
            serving: machine.is_this,
            start_allowed: machine.id == LAPTOP,
            asks_permission: true,
            ..RoleFacts::default()
        };
        let facts = machine.facts.get_or_insert_with(Facts::default);
        facts.version = "0.3.0".into();
        facts.roles = Some(roles);
    }
    state
}

pub fn with(dialogs: Vec<Item>) -> State {
    let mut state = quiet();
    state.status.dialogs = dialogs;
    state
}

pub fn with_device() -> State {
    let mut state = quiet();
    add_device(&mut state.status);
    state
}

pub fn add_device(status: &mut Status) {
    let page = status.roles.page.get_or_insert_with(page);
    page.new = vec![signed_in()];
    status.phones.push(signed_in().name);
}

pub fn away(restartable: bool, failure: Option<Failure>) -> State {
    let mut state = quiet();
    state.status.roles.leading = Leading::Away {
        missing: None,
        removed: false,
        agent: "docs@desk".parse().unwrap(),
        since: now() - 7 * MINUTE,
        restartable,
        failure,
    };
    state
}

pub fn not_logged_in() -> Failure {
    failure(
        "start.not_logged_in",
        "Claude Code is not logged in",
        "murmur cannot log in for you",
        "run `claude` on that machine and log in",
    )
}

/// No machine may start one.
pub fn forbid(status: &mut Status) {
    let facts = status.machines.iter_mut().filter_map(|m| m.facts.as_mut());
    for roles in facts.filter_map(|facts| facts.roles.as_mut()) {
        roles.start_allowed = false;
    }
}

/// Ends all dialogs, as their machine does.
pub fn close(state: &mut State, how: Closed) {
    for open in std::mem::take(&mut state.status.dialogs) {
        let closed = Event::DialogClosed {
            dialog: open.id,
            how,
        };
        let entry = item(LAPTOP, "laptop", 700 + open.id.sequence, 0, closed);
        state.history.insert(0, entry);
    }
}

/// Whether the daemon asks for the PIN first.
pub fn protected(request: &Request) -> bool {
    match request {
        Request::AnswerDialog { reply, .. } => *reply != DialogReply::Allow(false),
        Request::Page(_)
        | Request::StartLead { .. }
        | Request::WaitForLead
        | Request::AllowStart { .. } => true,
        _ => false,
    }
}

/// What the daemon of desk does with an answer.
pub fn answer(request: &Request, status: &mut Status) {
    match request {
        Request::AnswerDialog { dialog, .. } => status.dialogs.retain(|item| item.id != *dialog),
        Request::Page(ask) => {
            let Some(page) = &mut status.roles.page else {
                return;
            };
            match ask {
                PageAsk::Move { to } => {
                    page.picked.clone_from(to);
                    page.machine = to.clone().or(Some(label("desk")));
                }
                PageAsk::Never { machine, never } => {
                    for one in page.machines.iter_mut().filter(|one| one.name == *machine) {
                        one.never = *never;
                    }
                }
                PageAsk::Known { device } => page.new.retain(|one| one.device != *device),
                PageAsk::EndAll { .. } => {
                    page.new.clear();
                    status.phones.clear();
                }
                PageAsk::SignIn { .. } => {}
            }
        }
        Request::RevokePhone { phone } => {
            status.phones.retain(|one| one != phone);
            if let Some(page) = &mut status.roles.page {
                page.new.retain(|one| one.name != *phone);
            }
        }
        Request::StartLead { machine, .. } => {
            let machine = machine.clone();
            status.roles.leading = Leading::Starting { machine };
        }
        Request::WaitForLead => {
            if let Leading::Away { agent, .. } = &status.roles.leading {
                let agent = agent.clone();
                status.roles.leading = Leading::Waiting {
                    agent,
                    removed: false,
                };
            }
        }
        Request::AllowStart { allowed } => {
            status.roles.tells_starts = false;
            let own = status.machines.iter_mut().find(|m| m.id == DESK);
            let facts = own.and_then(|own| own.facts.as_mut());
            if let Some(roles) = facts.and_then(|facts| facts.roles.as_mut()) {
                roles.start_allowed = *allowed;
            }
        }
        _ => {}
    }
}
