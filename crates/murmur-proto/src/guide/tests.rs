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

#[test]
fn a_new_room_goes_from_step_to_step() {
    let mut now = status(&[machine("desk", &[])]);
    assert_eq!(marks(&now), "dnllllooooo");
    assert_eq!(
        step(&now, Step::Machines).state,
        "Only desk is in the room."
    );
    assert!(Guide::of(&now).unwrap().is_on_home());

    now = status(&[machine("desk", &[]), machine("laptop", &[])]);
    assert_eq!(marks(&now), "ddnlllooooo");
    assert_eq!(
        step(&now, Step::Machines).state,
        "In the room: desk, laptop."
    );

    now = status(&[machine("desk", &["api"]), machine("laptop", &["web"])]);
    assert_eq!(marks(&now), "dddnllooooo");
    assert_eq!(step(&now, Step::Roles).action, Some("Choose the lead"));

    now.lead = Some("api@desk".parse().unwrap());
    now.settings.lacks = Vec::new();
    assert_eq!(marks(&now), "ddddnlooooo");
    now.settings.approval = Some(Policy::Ask);
    assert_eq!(marks(&now), "dddddnooooo");
    let talk = step(&now, Step::Talk);
    assert_eq!(
        talk.state,
        "Write to api@desk. The answer then appears in the Inbox."
    );

    now.guide.as_mut().unwrap().talked = true;
    let guide = Guide::of(&now).unwrap();
    assert_eq!(marks(&now), "ddddddooooo");
    assert!(guide.is_ready && !guide.is_on_home() && guide.quiet.is_none());
    assert_eq!(guide.progress(), "6 of 6 done");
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
    assert_eq!(marks(&now), "dsnlsl".to_owned() + "sssss");
}

/// An older daemon does not know of it, and a list of guesses would only disturb.
#[test]
fn nothing_is_shown_without_facts_or_without_a_room() {
    let mut now = status(&[machine("desk", &[])]);
    now.guide = None;
    assert_eq!(Guide::of(&now), None);
    now.guide = Some(GuideFacts::default());
    now.room = None;
    assert_eq!(Guide::of(&now), None);
    let later = r#"{"talked":true,"skipped":["dancing"],"more":1}"#;
    let read: GuideFacts = serde_json::from_str(later).unwrap();
    assert!(read.talked && read.skipped.is_empty());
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
    assert_eq!(
        copied(&now),
        [
            address,
            "murmur plugin install",
            "",
            "murmur agents start",
            "/murmur"
        ]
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
    assert_eq!(step(&now, Step::Roles).action, Some("New agent"));
}

/// The limits of docs/STYLE.md.
#[test]
fn every_sentence_is_short() {
    let mut texts = vec![ASK.to_owned(), AUTO.to_owned()];
    for agents in [&[][..], &["api"], &["api", "web"]] {
        for step in Guide::of(&status(&[machine("desk", agents)]))
            .unwrap()
            .steps
        {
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
