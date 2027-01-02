#![allow(clippy::unwrap_used)]

use super::*;
use crate::Facts;

fn machine(name: &str, agents: &[&str]) -> serde_json::Value {
    let agents: Vec<_> = agents
        .iter()
        .map(|name| {
            serde_json::json!({ "name": name, "title": "", "status": "idle", "folder": "/a",
                "activity": "", "since": 1, "policy": { "policy": "ask", "source": "default" } })
        })
        .collect();
    let id = vec![name.len(); 32];
    serde_json::json!({ "id": id, "name": name, "is_this": name == "desk", "online": true,
        "round_trip_micros": null, "queued": 0, "agents": agents })
}

fn status(machines: &[serde_json::Value]) -> Status {
    let json = serde_json::json!({ "version": "1", "session": "home", "machines": machines,
        "approvals": [], "transfers": [], "web": null, "phones": [], "pin_set": false,
        "guide": {}, "settings": { "lacks": ["lead", "worker"] } });
    serde_json::from_value(json).unwrap()
}

fn marks(status: &Status) -> String {
    let guide = Guide::of(status).unwrap();
    let marks = guide.steps.iter().map(|step| match step.mark {
        GuideMark::Done => 'd',
        GuideMark::Now => 'n',
        GuideMark::Later => 'l',
        GuideMark::Optional => 'o',
        GuideMark::Skipped => 's',
    });
    marks.collect()
}

fn step(status: &Status, step: Step) -> GuideStep {
    let steps = Guide::of(status).unwrap().steps;
    steps.into_iter().find(|one| one.step == step).unwrap()
}

/// A machine that is in no room, as its daemon describes it.
fn alone(facts: GuideFacts) -> Status {
    Status {
        room: None,
        guide: Some(facts),
        ..status(&[])
    }
}

#[test]
fn a_person_counts_three_steps() {
    let titles = Step::FIRST.map(Step::title);
    assert_eq!(
        titles,
        [
            "This machine is on the net",
            "Your room and your password",
            "The first agent answers"
        ]
    );
    let mut now = alone(GuideFacts::default());
    assert_eq!(marks(&now), "dnl");
    assert!(Guide::of(&now).unwrap().is_on_home());

    now = status(&[machine("desk", &[])]);
    assert_eq!(marks(&now), "ddnooooooooo");
    assert_eq!(Guide::of(&now).unwrap().progress(), "2 of 3 done");
    assert_eq!(step(&now, Step::Room).state, "desk is in the room home.");
    let talk = step(&now, Step::Talk);
    assert_eq!((talk.action, talk.other), (Some(START), Some(ADD_OPEN)));

    now = status(&[machine("desk", &["api"])]);
    now.lead = Some("api@desk".parse().unwrap());
    let talk = step(&now, Step::Talk);
    assert_eq!((talk.action, talk.other), (Some("Write a message"), None));
    assert_eq!(
        talk.state,
        "Write to api@desk. The answer then appears in the Inbox."
    );
    assert!(talk.lines.is_empty());

    now.guide.as_mut().unwrap().talked = true;
    let guide = Guide::of(&now).unwrap();
    assert_eq!(&marks(&now)[..3], "ddd");
    assert!(guide.is_ready && !guide.is_on_home() && guide.now().is_none());
    assert_eq!(guide.progress(), "3 of 3 done");
}

#[test]
fn each_state_of_the_net_says_what_to_do() {
    for (net, name, mark, says, copy) in [
        (
            SetupState::OnNet,
            Some("a.example"),
            'd',
            "The net is a.example.",
            None,
        ),
        (
            SetupState::NoInternet,
            None,
            'd',
            "Connect this machine",
            None,
        ),
        (
            SetupState::NoTailscale,
            None,
            'n',
            "not installed",
            Some("https://tailscale.com/download"),
        ),
        (
            SetupState::SignedOut,
            None,
            'n',
            "not signed in",
            Some("tailscale login"),
        ),
        (
            SetupState::TailscaleOff,
            None,
            'n',
            "turned off",
            Some("tailscale up"),
        ),
        (
            SetupState::TailscaleDown,
            None,
            'n',
            "does not answer",
            None,
        ),
        (SetupState::WaitsForNet, None, 'n', "administrator", None),
    ] {
        let now = alone(GuideFacts {
            net: Some(net),
            net_name: name.map(String::from),
            ..GuideFacts::default()
        });
        assert!(marks(&now).starts_with(mark), "{net:?}");
        let step = step(&now, Step::Net);
        assert!(step.state.contains(says), "{net:?}: {}", step.state);
        // murmur changes nothing in Tailscale, so there is no button for it.
        assert_eq!(step.action, None);
        let found = step.lines.iter().find_map(|line| line.copy.as_deref());
        assert_eq!(found, copy, "{net:?}");
    }
}

#[test]
fn a_room_that_works_stays_so_while_the_net_is_away() {
    let mut now = status(&[machine("desk", &["api"])]);
    let facts = now.guide.as_mut().unwrap();
    facts.net = Some(SetupState::TailscaleOff);
    assert_eq!(&marks(&now)[..3], "ndl");
    now.guide.as_mut().unwrap().talked = true;
    assert!(Guide::of(&now).unwrap().is_ready);
}

/// A second room by mistake is the most common trouble.
#[test]
fn a_room_on_another_machine_is_offered_first() {
    let mut facts = GuideFacts::default();
    let room = |facts: &GuideFacts| step(&alone(facts.clone()), Step::Room);
    assert_eq!(
        room(&facts).state,
        "murmur looks for your other machines now."
    );
    facts.looked = true;
    let none = room(&facts);
    assert!(none.state.starts_with("No other machine"), "{}", none.state);
    assert_eq!((none.action, none.other), (Some(CREATE), Some(JOIN)));
    facts.elsewhere = vec!["laptop".parse().unwrap(), "tower".parse().unwrap()];
    let found = room(&facts);
    assert_eq!(found.state, "murmur runs on laptop and on tower already.");
    assert_eq!((found.action, found.other), (Some(LOG_IN), Some(CREATE)));
}

#[test]
fn without_claude_code_there_is_nothing_to_start() {
    let mut now = status(&[machine("desk", &[])]);
    for (claude, says, action) in [
        (ClaudeThere::Missing, "is not installed", None),
        (ClaudeThere::NoPlugin, "does not know murmur", Some(START)),
        (ClaudeThere::Ready, "No agent is in the room", Some(START)),
    ] {
        now.machines[0].facts = Some(Facts {
            tools: Some(Tools { claude, keys: None }),
            ..Facts::default()
        });
        let talk = step(&now, Step::Talk);
        assert!(talk.state.contains(says), "{}", talk.state);
        assert_eq!(talk.action, action);
        assert_eq!(talk.other.is_some(), action.is_some());
        // A machine that can start one needs no line. Nothing has to be typed there.
        assert_eq!(talk.lines.len(), usize::from(claude != ClaudeThere::Ready));
    }
}

#[test]
fn what_can_be_added_follows_the_room() {
    let mut now = status(&[machine("desk", &["api"]), machine("laptop", &["web"])]);
    assert_eq!(marks(&now), "ddnddooooooo");
    assert_eq!(
        step(&now, Step::Machines).state,
        "In the room: desk, laptop."
    );
    // Nobody but the lead is there.
    assert_eq!(step(&now, Step::Roles).action, Some(START));
    let works =
        serde_json::json!([{ "agent": { "agent": "web", "machine": "laptop" }, "roles": [] }]);
    now.settings.agents = serde_json::from_value(works).unwrap();
    assert_eq!(step(&now, Step::Roles).action, Some("Choose a worker"));
    now.settings.lacks = vec![Lack::Lead];
    assert_eq!(step(&now, Step::Roles).action, None);
    now.lead = Some("api@desk".parse().unwrap());
    now.settings.lacks = Vec::new();
    now.settings.approval = Some(Policy::Ask);
    assert_eq!(marks(&now), "ddndddd".to_owned() + "ooooo");
}

#[test]
fn a_room_that_works_shows_at_most_one_quiet_line() {
    let mut now = status(&[machine("desk", &["api", "web"])]);
    now.lead = Some("api@desk".parse().unwrap());
    now.settings.lacks = Vec::new();
    now.guide.as_mut().unwrap().talked = true;
    let quiet = |now: &Status| Guide::of(now).unwrap().quiet;
    assert!(!Guide::of(&now).unwrap().is_on_home());
    assert_eq!(
        quiet(&now).unwrap(),
        "Your room works. Not set up yet: Your other machines."
    );
    now.guide.as_mut().unwrap().skipped = vec![Step::Machines];
    assert_eq!(
        quiet(&now).unwrap(),
        "Your room works. Not set up yet: Messages between agents."
    );
    now.guide.as_mut().unwrap().hidden = true;
    assert_eq!(quiet(&now), None);
}

#[test]
fn only_what_a_room_can_do_without_is_skipped() {
    let mut now = status(&[machine("desk", &[])]);
    now.guide.as_mut().unwrap().skipped = Step::ALL.to_vec();
    assert_eq!(marks(&now), "ddn".to_owned() + "sssssssss");
}

/// An older daemon does not know of it, and a list of guesses would only disturb.
#[test]
fn nothing_is_shown_without_facts() {
    let mut now = status(&[machine("desk", &[])]);
    now.guide = None;
    assert_eq!(Guide::of(&now), None);
    let later = r#"{"talked":true,"skipped":["dancing"],"net":"on_the_moon","more":1}"#;
    let read: GuideFacts = serde_json::from_str(later).unwrap();
    assert!(read.talked && read.skipped.is_empty() && read.net.is_none());
}

#[test]
fn each_machine_says_what_its_claude_needs() {
    let names = ["desk", "laptop", "server", "tower-pc"];
    let mut now = status(&names.map(|name| machine(name, &[])));
    let there = [
        ClaudeThere::Missing,
        ClaudeThere::NoPlugin,
        ClaudeThere::Ready,
    ];
    for (machine, claude) in now.machines.iter_mut().zip(there) {
        let tools = Some(Tools { claude, keys: None });
        machine.facts = Some(Facts {
            tools,
            ..Facts::default()
        });
    }
    now.machines[3].online = false;
    let copied = |now: &Status| -> Vec<_> {
        let lines = step(now, Step::Agents).lines.into_iter();
        lines.map(|line| line.copy.unwrap_or_default()).collect()
    };
    let address = "https://claude.com/claude-code";
    assert_eq!(copied(&now), [address, "murmur plugin install", ""]);
    let agents = step(&now, Step::Agents);
    assert_eq!((agents.action, agents.other), (Some(START), Some(ADD_OPEN)));
    assert!(
        agents
            .lines
            .iter()
            .all(|line| !line.text.contains("/murmur"))
    );
    now.machines[0].agents = status(&[machine("desk", &["api"])]).machines[0]
        .agents
        .clone();
    assert_eq!(step(&now, Step::Agents).lines[0].text, "desk: 1 agent.");
}

#[test]
fn shortcuts_are_done_when_no_machine_is_left() {
    let mut now = status(&[machine("desk", &[]), machine("laptop", &[])]);
    let set = |now: &mut Status, at: usize, keys| {
        let tools = Some(Tools {
            claude: ClaudeThere::Ready,
            keys,
        });
        now.machines[at].facts = Some(Facts {
            tools,
            ..Facts::default()
        });
    };
    set(&mut now, 0, Some(true));
    set(&mut now, 1, Some(false));
    assert_eq!(step(&now, Step::Keys).lines[0].text, "Type this on laptop.");
    // Without a desktop there are none.
    set(&mut now, 1, None);
    assert_eq!(step(&now, Step::Keys).mark, GuideMark::Done);
}

#[test]
fn a_lead_alone_is_not_enough() {
    let mut now = status(&[machine("desk", &["api"])]);
    now.lead = Some("api@desk".parse().unwrap());
    now.settings.lacks = vec![Lack::Worker];
    assert_eq!(step(&now, Step::Roles).state, "The room needs a worker.");
    let roles = step(&now, Step::Roles);
    assert_eq!((roles.action, roles.other), (Some(START), Some(ADD_OPEN)));
}

/// The limits of docs/STYLE.md.
#[test]
fn every_sentence_is_short() {
    let mut texts = vec![ASK.to_owned(), AUTO.to_owned()];
    let rooms = [&[][..], &["api"], &["api", "web"]];
    let rooms = rooms.map(|agents| status(&[machine("desk", agents)]));
    let nets = SetupState::ALL.map(|net| {
        alone(GuideFacts {
            net: Some(net),
            ..GuideFacts::default()
        })
    });
    for status in rooms.iter().chain(&nets) {
        for step in Guide::of(status).unwrap().steps {
            texts.extend([step.why.to_owned(), step.state]);
            texts.extend(step.lines.into_iter().map(|line| line.text));
        }
    }
    for text in texts {
        for sentence in text.split_inclusive(['.', '?', ':']) {
            let words = sentence.split_whitespace().count();
            assert!(words <= 20, "{words}: {sentence}");
        }
    }
}
