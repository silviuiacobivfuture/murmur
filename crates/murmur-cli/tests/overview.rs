#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{NOW, World, agent, daemon, item, label, message, status};
use murmur_proto::{
    AgentStatus, Ask, Choice, Dialog, DialogReply, Event, Facts, Failure, Holder, Holding, Leading,
    Offer, Permission, Question, Request, Roles, Status,
};

fn question(text: &str) -> Event {
    Event::Question(Question {
        from: label("reviewer"),
        text: text.into(),
        why: String::new(),
        options: vec!["blue".into(), "green".into()],
    })
}

/// A room where something of everything is there.
fn busy() -> Status {
    let mut status = status();
    let facts = Facts {
        version: "0.5.0".into(),
        ..Facts::default()
    };
    status.machines[0].facts = Some(facts.clone());
    status.machines[1].facts = Some(facts);
    let long = "a-very-long-agent-name-that-says-what-it-does";
    let more = agent(long, "", AgentStatus::Idle, "Needs a permission");
    status.machines[0].agents.push(more);
    status.lead = Some("builder@desk".parse().unwrap());
    status.web = Some("https://desk.example.ts.net:4781/".into());
    status.roles = Roles {
        main: Some(Holder {
            machine: label("desk"),
            is_chosen: false,
            state: Holding::Here,
            standing_in: None,
        }),
        leading: Leading::Here,
        ..Roles::default()
    };
    status.questions = vec![item(8, question("Which colour?"), None)];
    let choice = Choice {
        text: "Which database?".into(),
        header: "Database".into(),
        options: vec![Offer {
            label: "Postgres".into(),
            description: "Runs on its own.".into(),
        }],
        several: false,
    };
    let ask = [
        Ask::Questions(vec![choice]),
        Ask::Permission(Permission {
            tool: "Bash".into(),
            detail: "rm -r \x1b[2Jbuild".into(),
            is_cut: false,
        }),
    ];
    let dialogs = ask.into_iter().zip(10..).map(|(ask, sequence)| {
        let from = label("reviewer");
        item(sequence, Event::Dialog(Dialog { from, ask }), None)
    });
    status.dialogs = dialogs.collect();
    status.problems = vec![Failure {
        code: "peer.unreachable".into(),
        message: "laptop cannot be reached".into(),
        why: "it is off, or its firewall blocks murmur".into(),
        fix: "switch it on, or run `murmur fix` there".into(),
    }];
    status
}

/// What a terminal of this width shows, in colour or not.
async fn shown(line: &[&str], width: usize, color: bool, status: Status) -> String {
    let mut world = World::new();
    world.env.width = Some(width);
    (world.env.out_color, world.env.shades) = (color, color);
    assert_eq!(world.run(line, daemon(status, vec![])).await, 0);
    world.out.text()
}

fn without_colours(text: &str) -> String {
    let mut plain = String::new();
    let mut parts = text.split("\x1b[");
    plain += parts.next().unwrap();
    for part in parts {
        plain += part.split_once('m').expect("only colours are sent").1;
    }
    plain
}

#[tokio::test]
async fn the_overview_fits_and_means_the_same_without_colours() {
    for line in [["status"], ["concepts"]] {
        for width in [44, 60, 80, 120, 200] {
            let text = shown(&line, width, false, busy()).await;
            for line in text.lines() {
                assert!(line.chars().count() <= width, "{width}: {line}");
                assert!(!line.contains(char::is_control), "{line:?}");
            }
            let colored = shown(&line, width, true, busy()).await;
            assert!(colored.contains("\x1b["));
            assert_eq!(without_colours(&colored), text);
        }
    }
}

#[tokio::test]
async fn the_overview_shows_what_waits_first_and_how_to_answer_it() {
    let text = shown(&["status"], 100, false, busy()).await;
    let mut at = 0;
    for part in [
        "Room          home  yours",
        "Main machine  desk  this one",
        "Page          https://desk.example.ts.net:4781/",
        "Lead          builder@desk",
        "Waits for you  4",
        "Claude asks you",
        "reviewer@laptop asks you 1 question in Claude Code",
        "murmur questions answer bbbbbb-10",
        "reviewer@laptop asks you",
        "murmur questions answer bbbbbb-8 <text>",
        "Permissions",
        "reviewer@laptop wants to use Bash",
        "Between agents",
        "reviewer@laptop writes to builder@desk",
        "murmur approvals allow",
        "Problems  1",
        "fix: switch it on",
        "Machines and their agents  1 of 2 online",
        "builder  lead",
        "a-very-long-agent-name",
        "Projects  1 project",
        "SHOP  3 open tasks  builder@desk, reviewer@laptop",
        "murmur status --live",
    ] {
        let next = text[at..].find(part);
        at += next.unwrap_or_else(|| panic!("{part} is missing or too early: {text}"));
    }
}

#[tokio::test]
async fn the_overview_says_who_is_gone_and_does_not_flood() {
    let mut status = busy();
    status.approvals = (20..40).map(|n| message(n, "again")).collect();
    status.roles.leading = Leading::Away {
        agent: "builder@desk".parse().unwrap(),
        since: NOW - 300_000,
        restartable: true,
        failure: None,
        missing: Some("The room has no PIN. Set one with `murmur pin set`.".into()),
    };
    let holder = status.roles.main.as_mut().unwrap();
    holder.machine = label("laptop");
    holder.state = Holding::Replaced;
    holder.standing_in = Some(label("desk"));
    let text = shown(&["status"], 100, false, status).await;
    assert!(
        text.contains("The lead builder@desk is gone for 5m"),
        "{text}"
    );
    assert!(text.contains("laptop  is gone. desk stands in for it"));
    assert!(text.contains("and 18 more."));
    assert!(text.contains("Waits for you  24"));
    let text = shown(&["status"], 100, false, common::empty()).await;
    assert!(text.contains("murmur setup"), "{text}");
}

/// Programs that read the output keep the lines they know.
#[tokio::test]
async fn a_pipe_gets_no_overview() {
    let mut world = World::new();
    assert_eq!(world.run(&["status"], daemon(busy(), vec![])).await, 0);
    let text = world.out.text();
    assert!(
        text.starts_with("Room home, this machine is desk\n"),
        "{text}"
    );
    assert!(!text.contains("murmur concepts"));
}

#[tokio::test]
async fn concepts_use_the_own_names_or_an_example() {
    let text = shown(&["concepts"], 80, false, busy()).await;
    for part in [
        "Room home",
        "Machine desk  this one, the main machine",
        "Agent builder@desk  the lead",
        "Project SHOP  has builder@desk",
        "Lead",
        "PIN",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("This is an example"));

    let mut world = World::new();
    world.env.width = Some(80);
    assert_eq!(world.alone(&["concepts"]).await, 0);
    assert!(world.out.text().contains("This is an example"));

    let mut world = World::new();
    let code = world.run(&["concepts", "--json"], daemon(busy(), vec![]));
    assert_eq!(code.await, 0);
    let machine = &world.json()["concepts"][2];
    assert_eq!(machine["name"], "Machine");
    assert_eq!(machine["yours"], serde_json::json!(["desk", "laptop"]));
}

/// Without a terminal that can be drawn on, the live view stays lines of text.
#[tokio::test]
async fn both_live_views_are_the_same() {
    for line in [&["watch", "--json"][..], &["status", "--live", "--json"]] {
        let mut world = World::new();
        // Without news the command ends, which is enough to know that it runs.
        let reply = |request: &Request| match request {
            Request::Subscribe => common::refuse("made.up"),
            _ => murmur_proto::Reply::Done,
        };
        assert_eq!(world.run(line, reply).await, 1, "{line:?}");
        assert!(world.err.text().contains("made.up") || world.out.text().contains("made.up"));
    }
}

/// `murmur` alone shows how things are, or offers setup, but only to a person.
#[tokio::test]
async fn murmur_without_a_command_is_the_way_in() {
    let mut world = World::new();
    assert_eq!(world.run(&[], daemon(status(), vec![])).await, 2);
    assert!(world.err.text().contains("Usage:"));

    let mut world = World::new();
    world.env.width = Some(80);
    world.person(&[]);
    assert_eq!(world.run(&[], daemon(status(), vec![])).await, 0);
    assert!(world.out.text().contains("Waits for you"));

    let mut world = World::new();
    world.env.width = Some(80);
    world.person(&["n"]);
    assert_eq!(world.alone(&[]).await, 0);
    assert!(world.err.text().contains("murmur setup"));
    let prompts = world.prompts.lock().unwrap().join("|");
    assert!(prompts.contains("Set up murmur now? [Y/n]"));

    // Nothing inside Claude Code is a person.
    let mut world = World::new();
    world.env.width = Some(80);
    world.env.inside_claude = true;
    world.person(&[]);
    assert_eq!(world.alone(&[]).await, 2);
}

#[tokio::test]
async fn a_question_is_answered_with_a_number() {
    let mut world = World::new();
    let line = ["questions", "answer", "bbbbbb-8", "2"];
    let code = world.run(&line, daemon(busy(), vec![])).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let out = world.out.text();
    assert!(out.contains("Answered reviewer@laptop"), "{out}");
    let [Request::Send { text, reply_to, .. }] = &world.changes()[..] else {
        panic!("{:?}", world.changes());
    };
    assert_eq!((text.as_str(), reply_to.is_some()), ("green", true));
}

/// Claude with a question that takes one choice, and one that takes several.
fn two_questions() -> murmur_proto::Status {
    let mut status = busy();
    let Event::Dialog(Dialog {
        ask: Ask::Questions(asked),
        ..
    }) = &mut status.dialogs[0].event
    else {
        panic!("no questions");
    };
    let mut second = asked[0].clone();
    second.text = "Which extras?".into();
    second.several = true;
    second.options.extend(["Logo", "Map"].map(|name| Offer {
        label: name.into(),
        description: String::new(),
    }));
    asked.push(second);
    status
}

#[tokio::test]
async fn questions_of_claude_itself_are_listed_and_answered() {
    let text = shown(&["questions"], 100, false, two_questions()).await;
    let mut at = 0;
    for part in [
        "reviewer@laptop asks you 2 questions in Claude Code  bbbbbb-10",
        "It stands still for",
        "Which database?",
        "1. Postgres",
        "Which extras?",
        "Choose one or more.",
        "3. Map",
        "Which colour?",
        "one answer for each question",
    ] {
        let next = text[at..].find(part);
        at += next.unwrap_or_else(|| panic!("{part} is missing or too early: {text}"));
    }
    // A permission is no question.
    assert!(!text.contains("rm -r"), "{text}");

    let mut world = World::new();
    let line = ["questions", "answer", "bbbbbb-10", "My own", "3,1"];
    let code = world.run(&line, daemon(two_questions(), vec![])).await;
    assert_eq!(code, 0, "{}", world.err.text());
    assert!(world.out.text().contains("Answered reviewer@laptop"));
    let [Request::AnswerDialog { dialog, reply }] = &world.changes()[..] else {
        panic!("{:?}", world.changes());
    };
    assert_eq!(dialog.sequence, 10);
    let DialogReply::Picks(picks) = reply else {
        panic!("{reply:?}");
    };
    assert_eq!(
        (picks[0].other.as_str(), picks[0].options.len()),
        ("My own", 0)
    );
    assert_eq!(
        (picks[1].other.as_str(), &picks[1].options[..]),
        ("", &[0, 2][..])
    );
}

#[tokio::test]
async fn a_note_goes_with_an_answer_to_claude() {
    let mut world = World::new();
    let answers = ["questions", "answer", "bbbbbb-10", "1", "2"];
    let line = [&answers[..], &["--note", " 2 = a=b is fine "]].concat();
    let code = world.run(&line, daemon(two_questions(), vec![])).await;
    assert_eq!(code, 0, "{}", world.err.text());
    let changes = world.changes();
    let [Request::AnswerDialog { reply, .. }] = &changes[..] else {
        panic!("{changes:?}");
    };
    let DialogReply::Picks(picks) = reply else {
        panic!("{reply:?}");
    };
    let notes: Vec<_> = picks.iter().map(|pick| pick.notes.as_str()).collect();
    assert_eq!(notes, ["", "a=b is fine"]);
    for (id, notes, says) in [
        ("bbbbbb-10", &["no number"][..], "which question it is for"),
        ("bbbbbb-10", &["3=x"], "which question it is for"),
        ("bbbbbb-10", &["1=x", "1=y"], "question 1 has two notes"),
        ("bbbbbb-10", &["1= "], "nothing to send"),
        ("bbbbbb-8", &["x"], "Claude asks itself takes a note"),
    ] {
        let mut line = vec!["questions", "answer", id, "1"];
        line.extend((id == "bbbbbb-10").then_some("2"));
        line.extend(notes.iter().flat_map(|note| ["--note", note]));
        let mut world = World::new();
        let code = world.run(&line, daemon(two_questions(), vec![])).await;
        assert_eq!(code, 2, "{notes:?}");
        assert!(world.err.text().contains(says), "{}", world.err.text());
        assert!(world.changes().is_empty());
    }
}

#[tokio::test]
async fn wrong_answers_to_claude_send_nothing() {
    for (answers, says) in [
        (&["1"][..], "there is 1 answer for 2 questions"),
        (
            &["2", "1"],
            "2 is not one of the choices of \"Which database?\"",
        ),
        (&["1", "4"], "4 is not one of the choices"),
        (&["1,1,2", "1"], "is not one of the choices"),
        (&[" ", "1"], "nothing to send"),
        // No terminal to choose on.
        (&[], "terminal"),
    ] {
        let mut world = World::new();
        let line = [&["questions", "answer", "bbbbbb-10"][..], answers].concat();
        let code = world.run(&line, daemon(two_questions(), vec![])).await;
        assert_eq!(code, 2, "{answers:?}");
        assert!(world.err.text().contains(says), "{}", world.err.text());
        assert!(world.changes().is_empty());
    }
    // Permissions are not answered this way, and an agent answers nothing.
    for (id, inside) in [("bbbbbb-11", false), ("bbbbbb-10", true)] {
        let mut world = World::new();
        world.env.inside_claude = inside;
        let line = ["questions", "answer", id, "1", "1"];
        assert_ne!(world.run(&line, daemon(two_questions(), vec![])).await, 0);
        assert!(world.changes().is_empty());
    }
}
