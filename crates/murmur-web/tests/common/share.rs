//! A room shared with another person, from both sides: ann owns desk and attic, and bo has
//! the laptop. `desk` is the only machine that bo may see at first.

use murmur_proto::{
    Ask, Choice, Danger, Dialog, Event, Failure, GuestAct, GuestAgent, GuestAnswer, GuestAsk,
    GuestDone, GuestView, HumanInfo, Item, Offer, Question, Reply, ShareAsk, ShareInfo, ShareLevel,
    ShareRefusal, ShareReply, SharedState, SharedView,
};

use serde_json::json;

use super::{
    World, cards,
    data::{self, MINUTE, label},
    files, own,
};

/// How many messages a machine shows at once.
const PAGE: usize = 50;

#[derive(Default)]
pub struct Shares {
    pub given: Vec<ShareInfo>,
    pub got: Vec<ShareInfo>,
    pub views: Vec<SharedView>,
    /// What comes before the history of the view.
    older: Vec<Item>,
    /// What bo did, newest first.
    done: Vec<GuestDone>,
    /// The answer to everything that a guest asks, in place of doing it.
    pub answer: Option<GuestAnswer>,
    /// Giving access fails with this.
    pub refuse: Option<Failure>,
}

impl Shares {
    fn view(&mut self) -> Option<&mut GuestView> {
        self.views.iter_mut().find_map(|one| match &mut one.state {
            SharedState::Open(view) => Some(&mut **view),
            _ => None,
        })
    }
}

pub fn answer(ask: &ShareAsk, world: &mut World) -> Reply {
    let shares = &mut world.shares;
    match ask {
        ShareAsk::Show => {
            if let Some(view) = shares.view() {
                view.now = data::now();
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
            let info = ShareInfo {
                human: Some(with.clone()),
                level: *level,
                machines: machines.clone(),
                until: millis.map(|millis| data::now() + millis),
                trusted: trusted.clone(),
            };
            shares.given.push(info);
        }
        ShareAsk::Done { by } => {
            let done = match by.as_str() {
                "bo" => shares.done.clone(),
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
            let number = 9000 + u64::try_from(view.history.len()).unwrap();
            let to = format!("{agent}@desk");
            let mut item = data::message(number, (1, "desk", ""), (1, &to), 0, text);
            (item.by_guest, item.state) = (Some("bo".into()), None);
            view.history.insert(0, item);
        }
        GuestAct::Start { unasked: true, .. } => {
            return GuestAnswer::AsksOwner(Danger::StartUnasked);
        }
        GuestAct::Policy { .. } => return GuestAnswer::AsksOwner(Danger::LooserPolicy),
        GuestAct::Start { .. } => unreachable!("the page says how it starts"),
        GuestAct::Run { .. } | GuestAct::Set { .. } => {}
        GuestAct::Remove { .. } => return GuestAnswer::AsksOwner(Danger::RemoveAgent),
        GuestAct::Stop { agent } => {
            for one in view.agents.iter_mut().filter(|one| one.name == *agent) {
                one.status = murmur_proto::AgentStatus::Offline;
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

fn human(name: &str, you: &str, machines: &[&str]) -> HumanInfo {
    HumanInfo {
        name: Some(label(name)),
        is_owner: name == "ann",
        is_you: name == you,
        machines: machines.iter().map(|name| label(name)).collect(),
        chat: None,
    }
}

/// Gives the machines of the usual world the names and owners of this one.
fn room(world: &mut World, you: &str) {
    let names = [("station", "desk"), ("build-box", "attic")];
    world.status.machines.truncate(3);
    let rename = |text: String| {
        names.iter().fold(text, |text, (old, new)| {
            text.replace(&format!("\"{old}\""), &format!("\"{new}\""))
                .replace(&format!("@{old}"), &format!("@{new}"))
        })
    };
    let status = rename(serde_json::to_string(&world.status).unwrap());
    world.status = serde_json::from_str(&status).unwrap();
    let history = rename(serde_json::to_string(&world.history).unwrap());
    world.history = serde_json::from_str(&history).unwrap();
    let status = &mut world.status;
    for machine in &mut status.machines {
        let owner = if machine.name.as_str() == "laptop" {
            "bo"
        } else {
            "ann"
        };
        machine.human = Some(label(owner));
        machine.is_foreign = owner != you;
        machine.is_this = machine.name.as_str() == if you == "ann" { "desk" } else { "laptop" };
    }
    status.humans = vec![
        human("ann", you, &["attic", "desk"]),
        human("bo", you, &["laptop"]),
    ];
    status.room = Some(label("shop"));
    status.approvals.clear();
    status.transfers.clear();
    own::calm(status);
}

fn info(human: &str, level: ShareLevel, minutes: u64) -> ShareInfo {
    ShareInfo {
        human: Some(label(human)),
        level,
        machines: vec![label("desk")],
        until: Some(data::now() + minutes * MINUTE),
        trusted: Vec::new(),
    }
}

fn agent(name: &str, title: &str, is_working: bool, activity: &str) -> GuestAgent {
    GuestAgent {
        name: label(name),
        title: title.into(),
        status: match is_working {
            true => murmur_proto::AgentStatus::Working,
            false => murmur_proto::AgentStatus::Idle,
        },
        activity: activity.into(),
        since: data::now() - 12 * MINUTE,
        loan: None,
    }
}

/// Written at the desk. The first words are from ann, and every fourth one from bo.
fn said(from: usize, count: usize) -> Vec<Item> {
    let all = (from..from + count).map(|place| {
        let number = 7000 - u64::try_from(place).unwrap();
        let minutes = 3 + u64::try_from(place).unwrap() * 7;
        let (sender, text) = match place % 4 {
            0 => (
                "docs",
                "The page has the new prices. I left the old list in the folder.",
            ),
            1 => ("", "Please put the new prices on the page."),
            2 => (
                "api",
                "All tests pass. The release can go out when you say so.",
            ),
            _ => ("", "Use the list for Switzerland."),
        };
        let to = if place % 4 == 2 {
            "api@desk"
        } else {
            "docs@desk"
        };
        let mut item = data::message(number, (1, "desk", sender), (1, to), minutes, text);
        item.state = None;
        if let (0, Event::Message(message)) = (place, &mut item.event) {
            message.attachments = vec![files::attached(0xa4), files::attached(0xa2)];
        }
        if place % 4 == 3 {
            item.by_guest = Some("bo".into());
        }
        item
    });
    all.collect()
}

fn done() -> Vec<GuestDone> {
    let id = json!({"author": data::id(1), "sequence": 810});
    let acts = json!([
        {"write": {"agent": "release-notes", "text": "Use the list for Switzerland."}},
        {"decide": {"message": id, "allow": true}},
        {"reply": {"question": id, "text": "Yes, publish it today."}},
        {"dialog": {"dialog": id, "reply": {"allow": false}}},
        null,
        {"start": {"agent": "api-review", "unasked": true}},
        {"stop": {"agent": "api-review"}},
        {"remove": {"agent": "old-prices"}},
    ]);
    let acts: Vec<Option<GuestAct>> = serde_json::from_value(acts).unwrap();
    let done = acts.into_iter().zip(1..).map(|(act, place)| {
        let millis = data::now() - place * 9 * MINUTE;
        let at = murmur_core::Timestamp { millis, counter: 0 };
        let machine = label("desk");
        GuestDone { at, machine, act }
    });
    done.collect()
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
    let ask = |n, minutes, from: &str, ask| {
        let from = label(from);
        let event = Event::Dialog(Dialog { from, ask });
        data::event(n, (1, "desk"), minutes, event)
    };
    let mut permission = cards::permission(812, "npm run release".into(), false);
    permission = match permission.event {
        Event::Dialog(dialog) => ask(812, 2, "api", dialog.ask),
        _ => unreachable!(),
    };
    vec![
        permission,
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
        machine: label("desk"),
        level,
        until: Some(data::now() + 478 * MINUTE),
        now: data::now(),
        agents: vec![
            agent("api", "", true, "Running the tests before the release"),
            agent("docs", "", false, "Waiting for an answer about the prices"),
        ],
        approvals: vec![data::message(
            810,
            (1, "desk", "docs"),
            (1, "api@desk"),
            6,
            text,
        )],
        questions: vec![data::event(813, (1, "desk"), 9, question)],
        dialogs: dialogs(),
        history: said(0, PAGE),
    }
}

fn borrow(world: &mut World, level: ShareLevel) {
    room(world, "bo");
    let shares = &mut world.shares;
    shares.given.clear();
    shares.got = vec![info("ann", level, 478)];
    shares.views = vec![SharedView {
        human: Some(label("ann")),
        machine: label("desk"),
        state: SharedState::Open(Box::new(view(level))),
    }];
    shares.older = said(PAGE, 20);
}

fn level(name: &str) -> Option<ShareLevel> {
    Some(match name {
        "view" => ShareLevel::View,
        "answer" => ShareLevel::Answer,
        "full" => ShareLevel::Full,
        _ => return None,
    })
}

/// The scenes of the preview: `share owner [level]`, `share guest level`, and then `away`,
/// `expired`, `ended`, `refuse` or `calm`.
pub fn play(command: &str, world: &mut World) -> bool {
    let Some(scene) = command.strip_prefix("share ") else {
        return false;
    };
    let words: Vec<_> = scene.split(' ').collect();
    match words[..] {
        ["owner"] => room(world, "ann"),
        ["owner", name] => {
            room(world, "ann");
            world.shares.given = vec![info("bo", level(name).unwrap(), 478)];
            world.shares.done = done();
            let mut by_guest = said(0, 8);
            by_guest.retain(|item| item.by_guest.is_some());
            world.history.splice(0..0, by_guest);
        }
        ["guest", name] => borrow(world, level(name).unwrap()),
        ["away"] => world.shares.views[0].state = SharedState::Away,
        ["back", name] => {
            let level = level(name).unwrap();
            world.shares.got = vec![info("ann", level, 478)];
            let view = view(level);
            world.shares.views[0].state = SharedState::Open(Box::new(view));
        }
        ["expired"] => {
            world.shares.got[0].until = Some(data::now() - MINUTE);
            world.shares.views[0].state = SharedState::Ended;
        }
        ["ended"] => world.shares = Shares::default(),
        ["refuse"] => {
            world.shares.answer = Some(GuestAnswer::Refused(ShareRefusal::NoAccess));
        }
        ["calm"] => {
            let view = world.shares.view().unwrap();
            view.approvals.clear();
            view.questions.clear();
            view.dialogs.clear();
        }
        _ => return false,
    }
    true
}
