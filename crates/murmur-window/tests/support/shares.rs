//! Rooms that two people control: dan gives bob access at home, and ann gives dan access
//! in the office. The fake daemon keeps what was given and answers as the owner's would.

use murmur_core::Timestamp;
use murmur_proto::{
    AgentStatus, Ask, Choice, Danger, Delivery, Dialog, Event, Failure, GuestAct, GuestAgent,
    GuestAnswer, GuestAsk, GuestDone, GuestView, Item, Offer, Permission, Question, Reply,
    ShareAsk, ShareInfo, ShareLevel, ShareRefusal, ShareReply, SharedState, SharedView,
};

use super::{
    State,
    data::{self, LAPTOP, Letter, MINUTE, label, letter, now},
    people,
};

/// How many messages a machine shows at once.
const PAGE: usize = 50;

#[derive(Default)]
pub struct Shares {
    pub given: Vec<ShareInfo>,
    pub got: Vec<ShareInfo>,
    pub views: Vec<SharedView>,
    /// What comes before the history of the view.
    pub older: Vec<Item>,
    /// What the guest had done, newest first.
    pub done: Vec<GuestDone>,
    /// The answer to everything that a guest asks, in place of doing it.
    pub answer: Option<GuestAnswer>,
    /// Giving access fails with this.
    pub refuse: Option<Failure>,
}

impl Shares {
    pub fn view(&mut self) -> Option<&mut GuestView> {
        self.views.iter_mut().find_map(|one| match &mut one.state {
            SharedState::Open(view) => Some(&mut **view),
            _ => None,
        })
    }
}

/// What the window asks by itself.
pub fn reads(ask: &ShareAsk) -> bool {
    match ask {
        ShareAsk::Show | ShareAsk::Done { .. } => true,
        ShareAsk::Guest { guest, .. } => matches!(guest, GuestAsk::Look { .. }),
        _ => false,
    }
}

pub fn answer(ask: &ShareAsk, state: &mut State) -> Reply {
    let shares = &mut state.shares;
    match ask {
        ShareAsk::Show => {
            if let Some(view) = shares.view() {
                view.now = now();
            }
            return Reply::Share(ShareReply::State {
                given: shares.given.clone(),
                got: shares.got.clone(),
                views: shares.views.clone(),
            });
        }
        ShareAsk::Give {
            with,
            level,
            machines,
            millis,
            trusted,
        } => {
            if let Some(failure) = &shares.refuse {
                return Reply::Failed(failure.clone());
            }
            shares.given.retain(|one| one.human.as_ref() != Some(with));
            shares.given.push(ShareInfo {
                human: Some(with.clone()),
                level: *level,
                machines: machines.clone(),
                until: millis.map(|millis| now() + millis),
                trusted: trusted.clone(),
            });
        }
        ShareAsk::Done { by } => {
            let done = match by.as_str() {
                "bob" => shares.done.clone(),
                _ => Vec::new(),
            };
            return Reply::Share(ShareReply::Done(done));
        }
        ShareAsk::End { with } => shares.given.retain(|one| one.human.as_ref() != Some(with)),
        ShareAsk::Guest { guest, .. } => {
            return Reply::Share(ShareReply::Answer(as_guest(shares, guest)));
        }
    }
    Reply::Done
}

fn as_guest(shares: &mut Shares, ask: &GuestAsk) -> GuestAnswer {
    if let Some(answer) = &shares.answer {
        return answer.clone();
    }
    let older = shares.older.clone();
    let Some(view) = shares.view() else {
        return GuestAnswer::Refused(ShareRefusal::NoAccess);
    };
    let act = match ask {
        GuestAsk::Look { before } => {
            let is_older = |item: &&Item| before.is_none_or(|before| item.timestamp < before);
            let history = older.iter().filter(is_older).take(PAGE).cloned().collect();
            return GuestAnswer::View(Box::new(GuestView {
                history,
                ..view.clone()
            }));
        }
        GuestAsk::Drive { .. } => {
            return GuestAnswer::Drive(Box::new(super::starts::drive::state()));
        }
        GuestAsk::Act(act) => act,
    };
    if view.level < act.needs() {
        return GuestAnswer::Refused(ShareRefusal::Level(act.needs()));
    }
    match act {
        GuestAct::Decide { message, .. } => view.approvals.retain(|one| one.id != *message),
        GuestAct::Reply { question, .. } => view.questions.retain(|one| one.id != *question),
        GuestAct::Dialog { dialog, .. } => view.dialogs.retain(|one| one.id != *dialog),
        GuestAct::Write { agent, text } => {
            let mut item = words(9_000, 0, None, agent.as_str(), text);
            item.by_guest = Some("dan".into());
            view.history.insert(0, item);
        }
        GuestAct::Run { .. } | GuestAct::Set { .. } => {}
        GuestAct::Start { .. } => return GuestAnswer::AsksOwner(Danger::StartUnasked),
        GuestAct::Policy { .. } => return GuestAnswer::AsksOwner(Danger::LooserPolicy),
        GuestAct::Remove { .. } => return GuestAnswer::AsksOwner(Danger::RemoveAgent),
        GuestAct::Stop { agent } => {
            for one in view.agents.iter_mut().filter(|one| one.name == *agent) {
                one.status = AgentStatus::Offline;
            }
        }
        GuestAct::Rename { agent, name } => {
            for one in view.agents.iter_mut().filter(|one| one.name == *agent) {
                one.name = name.clone();
            }
        }
    }
    GuestAnswer::Done
}

/// Something that was said on the laptop.
fn words(n: u64, minutes: u64, from: Option<&str>, to: &str, text: &str) -> Item {
    let to = format!("{to}@laptop");
    let written = Letter {
        from,
        on: "laptop",
        to: &to,
        group: None,
        text,
        state: Delivery::Delivered,
    };
    letter(n, minutes * MINUTE, &written)
}

/// The first words are from the owner, and every fourth one from the guest.
fn said(from: usize, count: usize) -> Vec<Item> {
    let all = (from..from + count).map(|place| {
        let place_ = u64::try_from(place).unwrap();
        let (n, minutes) = (7_000 - place_, 3 + place_ * 7);
        let price = "The page has the new prices. I left the old list in the folder.";
        let tests = "All tests pass. The release can go out when you say so.";
        let mut item = match place % 4 {
            0 => words(n, minutes, Some("docs"), "docs", price),
            1 => words(
                n,
                minutes,
                None,
                "docs",
                "Please put the new prices on the page.",
            ),
            2 => words(n, minutes, Some("api"), "api", tests),
            _ => words(n, minutes, None, "docs", "Use the list for Switzerland."),
        };
        if let (0, Event::Message(message)) = (place, &mut item.event) {
            message.attachments = vec![data::file("prices.md", 4_310)];
        }
        if place % 4 == 3 {
            item.by_guest = Some("dan".into());
        }
        item
    });
    all.collect()
}

fn agent(name: &str, status: AgentStatus, activity: &str) -> GuestAgent {
    GuestAgent {
        name: label(name),
        title: String::new(),
        status,
        activity: activity.into(),
        since: now() - 12 * MINUTE,
        loan: None,
    }
}

fn open(n: u64, minutes: u64, event: Event) -> Item {
    data::item(LAPTOP, "laptop", n, minutes * MINUTE, event)
}

fn dialogs() -> Vec<Item> {
    let offer = |label: &str, description: &str| Offer {
        label: label.into(),
        description: description.into(),
    };
    let choice = Choice {
        text: "Which price list is the right one?".into(),
        header: "Prices".into(),
        options: vec![
            offer("Switzerland", "In francs, with the tax."),
            offer("Austria", "In euros, with the tax."),
        ],
        several: false,
    };
    let permission = Permission {
        tool: "Bash".into(),
        detail: "npm run release".into(),
        is_cut: false,
    };
    let ask = |n, minutes, from: &str, ask| {
        let from = label(from);
        open(n, minutes, Event::Dialog(Dialog { from, ask }))
    };
    vec![
        ask(812, 2, "api", Ask::Permission(permission)),
        ask(811, 4, "docs", Ask::Questions(vec![choice])),
    ]
}

pub fn view(level: ShareLevel) -> GuestView {
    let question = Event::Question(Question {
        from: label("docs"),
        text: "Do I publish the page today?".into(),
        why: "The shop opens tomorrow.".into(),
        options: vec!["Yes".into(), "No".into()],
    });
    let text = "The list of prices is ready. Can you put it on the server?";
    GuestView {
        machine: label("laptop"),
        level,
        until: Some(now() + 478 * MINUTE),
        now: now(),
        agents: vec![
            agent(
                "api",
                AgentStatus::Working,
                "Running the tests before the release",
            ),
            agent(
                "docs",
                AgentStatus::Idle,
                "Waiting for an answer about the prices",
            ),
        ],
        approvals: vec![words(810, 6, Some("docs"), "api", text)],
        questions: vec![open(813, 9, question)],
        dialogs: dialogs(),
        history: said(0, PAGE),
    }
}

pub fn info(human: &str, level: ShareLevel, machine: &str) -> ShareInfo {
    ShareInfo {
        human: Some(label(human)),
        level,
        machines: vec![label(machine)],
        until: Some(now() + 478 * MINUTE),
        trusted: Vec::new(),
    }
}

/// What bob had done on the desk.
pub fn done() -> Vec<GuestDone> {
    let id = murmur_proto::EntryId {
        author: LAPTOP,
        sequence: 810,
    };
    let write = |agent: &str, text: &str| GuestAct::Write {
        agent: label(agent),
        text: text.into(),
    };
    let acts = [
        Some(write("reviewer", "Use the list for Switzerland.")),
        Some(GuestAct::Decide {
            message: id,
            allow: true,
        }),
        Some(GuestAct::Reply {
            question: id,
            text: "Yes, publish it today.".into(),
        }),
        None,
        Some(GuestAct::Stop {
            agent: label("old-prices"),
        }),
        Some(GuestAct::Rename {
            agent: label("web"),
            name: label("docs"),
        }),
        Some(GuestAct::Remove {
            agent: label("old-prices"),
        }),
    ];
    let done = acts.into_iter().zip(1..).map(|(act, place)| GuestDone {
        at: Timestamp {
            millis: now() - place * 9 * MINUTE,
            counter: 0,
        },
        machine: label("desk"),
        act,
    });
    done.collect()
}

/// The room of dan, who gave bob access to the desk if there is a level.
pub fn owner(level: Option<ShareLevel>) -> State {
    let mut state = people::shared();
    state.status.approvals.clear();
    let login = state.status.login.get_or_insert_default();
    (login.has_password, login.logged_in) = (true, true);
    for room in &mut state.status.rooms {
        room.waiting = 0;
    }
    state.elsewhere[0].1.status.approvals.clear();
    if let Some(level) = level {
        state.shares.given = vec![info("bob", level, "desk")];
        state.shares.done = done();
    }
    state
}

/// Dan has access to the laptop of ann in the office.
pub fn guest(level: ShareLevel) -> State {
    let mut state = owner(None);
    borrow(&mut state.elsewhere[0].1.shares, "ann", level);
    state
}

/// As long as the Human is not logged in, the daemon leaves out every word.
pub fn veil(state: &mut State) {
    state.status.login.get_or_insert_default().logged_in = false;
    let Some(view) = state.elsewhere[0].1.shares.view() else {
        return;
    };
    view.history.clear();
    for agent in &mut view.agents {
        agent.activity.clear();
    }
    let waiting = view.approvals.iter_mut().chain(&mut view.questions);
    for item in waiting.chain(&mut view.dialogs) {
        match &mut item.event {
            Event::Message(message) => message.text.clear(),
            Event::Question(question) => {
                question.text.clear();
                question.why.clear();
                question.options.clear();
            }
            Event::Dialog(dialog) => match &mut dialog.ask {
                Ask::Questions(all) => all.clear(),
                Ask::Permission(permission) => permission.detail.clear(),
            },
            _ => {}
        }
    }
}

/// The message that waits there is from an agent of dan.
pub fn from_dan(state: &mut State) {
    let Some(view) = state.elsewhere[0].1.shares.view() else {
        return;
    };
    (view.dialogs, view.questions) = (Vec::new(), Vec::new());
    for item in &mut view.approvals {
        item.other_human = Some("dan".into());
    }
}

pub fn borrow(shares: &mut Shares, human: &str, level: ShareLevel) {
    shares.got = vec![info(human, level, "laptop")];
    shares.views = vec![SharedView {
        human: Some(label(human)),
        machine: label("laptop"),
        state: SharedState::Open(Box::new(view(level))),
    }];
    shares.older = said(PAGE, 20);
}
