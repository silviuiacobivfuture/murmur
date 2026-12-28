//! What a new orchestrator is told.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{talk::*, *};
use murmur_engine::{Draft, Engine};
use murmur_proto::{Event, MAX_HANDOVER, Message, Sender};

/// `one@alpha` leads. It handed on a task and then went away.
fn abandoned() -> (Machine, Machine) {
    let (mut a, mut b) = pair();
    let (alpha, beta) = (&mut a.engine, &mut b.engine);
    let minute = |n: u64| 1_800_000_000_000 + n * 60_000;
    let both = |alpha: &mut Engine, beta: &mut Engine, n| sync_at(alpha, beta, minute(n));
    let team = |engine: &mut Engine, agent: &str| {
        let team = "core".parse().unwrap();
        let agent = agent.parse().unwrap();
        engine.set_team(team, agent, true, minute(0)).unwrap();
    };
    team(alpha, "one@alpha");
    team(alpha, "two@beta");
    // Finished long ago.
    say(alpha, None, "one@alpha", "Fix the login page", minute(1));
    read(alpha, "sa", minute(1));
    answer(alpha, "sa", "The login page works again", minute(2));
    // Handed on, and not back yet.
    say(alpha, None, "one@alpha", "Release version 3", minute(3));
    read(alpha, "sa", minute(3));
    say(
        alpha,
        Some("one"),
        "two@beta",
        "Please run all tests",
        minute(4),
    );
    answer(alpha, "sa", "I asked two to run the tests", minute(5));
    both(alpha, beta, 5);
    read(beta, "sb", minute(6));
    let question = beta.ask_human(
        "sb",
        "May I skip the slow ones?",
        "They take an hour",
        vec!["Yes".into(), "No".into()],
        minute(7),
    );
    // This one was never even read.
    both(alpha, beta, 7);
    say(alpha, None, "one@alpha", "Then write the news", minute(8));
    alpha.agent_offline("sa", minute(9)).unwrap();
    let reply = Draft {
        reply_to: Some(question.unwrap()),
        ..draft("Skip them this once".into())
    };
    both(alpha, beta, 9);
    write(alpha, None, "two@beta", reply, minute(10));
    beta.ask_human("sb", "Which tag?", "", vec![], minute(11))
        .unwrap();
    both(alpha, beta, 12);
    beta.set_remote_agents(alpha.id(), alpha.agents());
    alpha.set_remote_agents(beta.id(), beta.agents());
    (a, b)
}

#[test]
fn it_says_first_what_is_left_to_do_and_who_has_it() {
    let (a, b) = abandoned();
    for engine in [&a.engine, &b.engine] {
        let text = told(engine);
        assert!(text.contains("Until now one@alpha led."));
        let titles: Vec<_> = text.lines().filter(|line| line.starts_with("# ")).collect();
        assert_eq!(
            titles,
            [
                "# Open tasks from the Human (2)",
                "# Agents, and what each does",
                "# Waiting for the Human",
                "# Last results, newest first",
                "# What the Human decided, newest first",
                "# Teams",
            ]
        );
        let tasks = part(&text, "Open tasks");
        let place = |words: &str| {
            let found = tasks.find(words);
            found.unwrap_or_else(|| panic!("no {words:?} in {tasks}"))
        };
        assert!(place("| Then write the news") < place("| Release version 3"));
        assert!(place("one@alpha (arrived, not read yet)") < place("| Then write"));
        assert!(place("| Release") < place("one@alpha to two@beta"));
        assert!(place("delivered, nothing came back yet") < place("| Please run all tests"));
        assert!(place("| Please run") < place("| I asked two to run the tests"));
        assert!(!tasks.contains("login"));

        assert!(part(&text, "Agents").contains("- one@alpha, which led until now: gone since"));
        let waiting = part(&text, "Waiting");
        assert!(waiting.contains("| Which tag?") && !waiting.contains("slow ones"));
        assert!(part(&text, "Last results").contains("| The login page works again"));
        let decided = part(&text, "What the Human decided");
        assert!(decided.contains("\"May I skip the slow ones?\""));
        assert!(decided.contains("The Human wrote:\n| Skip them this once"));
        assert!(part(&text, "Teams").contains("@core: one@alpha, two@beta"));
    }
}

#[test]
fn a_restart_or_removal_of_the_old_one_loses_nothing() {
    let (a, mut b) = abandoned();
    let mut a = a.restart();
    let tasks = |engine: &Engine| {
        let text = told(engine);
        part(&text, "Open tasks").to_owned()
    };
    assert_eq!(tasks(&a.engine), tasks(&b.engine));
    // What it has not read is refused then, but the Human still wants it.
    a.engine.disable_agent("sa", 1_800_001_000_000).unwrap();
    sync_at(&mut a.engine, &mut b.engine, 1_800_001_000_000);
    let text = tasks(&b.engine);
    assert!(text.contains("never read: refused, or that agent is gone"));
    assert!(text.contains("| Then write the news"));
    b.engine
        .remove(&"alpha".parse().unwrap(), 1_800_002_000_000)
        .unwrap();
    let text = told(&b.engine);
    assert!(text.contains("| Then write the news"), "{text}");
}

#[test]
fn a_message_to_a_team_is_one_task() {
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    for agent in ["one@alpha", "two@beta"] {
        let agent = agent.parse().unwrap();
        a.engine
            .set_team("core".parse().unwrap(), agent, true, 1_000)
            .unwrap();
    }
    say(&mut a.engine, None, "@core", "Tidy up", 1_000);
    read(&mut a.engine, "sa", 1_000);
    answer(&mut a.engine, "sa", "Done here", 1_000);
    let text = told(&a.engine);
    let tasks = part(&text, "Open tasks");
    assert_eq!(tasks.matches("| Tidy up").count(), 1);
    assert!(tasks.contains("(1)"), "{tasks}");
    let to = "to @core: one@alpha (answered), two@beta (waits until that machine can be reached).";
    assert!(tasks.contains(to), "{tasks}");
    assert!(tasks.contains("| Done here"));
}

#[test]
fn a_flood_leaves_room_for_every_part_and_any_limit_holds() {
    let (mut a, mut b) = abandoned();
    allow_all(&mut b.engine);
    let now = 1_800_010_000_000;
    let long = "words and more words ".repeat(2_000);
    for n in 0..30 {
        say(
            &mut a.engine,
            None,
            "two@beta",
            &format!("Task {n}: {long}"),
            now + n,
        );
        say(&mut a.engine, Some("one"), "two@beta", &long, now + n);
    }
    for n in 0..20 {
        let engine = &mut a.engine;
        engine.ask_human("sa", &long, "", vec![], now + n).unwrap();
    }
    let text = told(&a.engine);
    assert!(text.len() > MAX_HANDOVER * 9 / 10);
    for title in ["Open tasks", "Agents", "Waiting", "Between", "Last results"] {
        assert!(part(&text, title).contains("\n- ") || title == "Open tasks");
    }
    assert!(part(&text, "Teams").contains("two@beta"));
    assert!(part(&text, "Open tasks").contains("\n| Then write the news"));
    assert!(text.contains("more did not fit"));
    // The Human's own words get more room than those of agents.
    let first = part(&text, "Open tasks").split("\n## ").nth(2).unwrap();
    assert!(first.len() > 400, "{first}");
    for limit in (0..3_000).step_by(311).chain([9_000, 40_000]) {
        assert!(a.engine.handover(limit).unwrap().len() <= limit);
    }
}

/// Claude Code names its sessions while they run, and the agents with them.
#[test]
fn an_agent_with_a_new_name_is_still_the_same() {
    let (a, mut b) = abandoned();
    let mut a = a.restart();
    let now = 1_800_001_000_000;
    let title = Some("Lead");
    a.engine.turn("sa", true, false, None, title, now).unwrap();
    let asked =
        a.engine.history(None, 50).unwrap().into_iter().find(
            |item| matches!(&item.event, Event::Message(m) if m.text == "Please run all tests"),
        );
    let reply = Draft {
        reply_to: Some(asked.unwrap().id),
        ..draft("All green".into())
    };
    b.engine
        .turn("sb", true, false, None, Some("Tester"), now)
        .unwrap();
    sync_at(&mut a.engine, &mut b.engine, now);
    b.engine.set_remote_agents(a.engine.id(), a.engine.agents());
    allow_all(&mut a.engine);
    write(&mut b.engine, Some("tester"), "lead@alpha", reply, now);
    sync_at(&mut a.engine, &mut b.engine, now);
    read(&mut a.engine, "sa", now);
    let text = told(&a.engine);
    assert!(text.contains("Until now lead@alpha led."));
    // It is not taken for one that has still to answer.
    let tasks = part(&text, "Open tasks");
    assert!(
        tasks.contains("(1)") && !tasks.contains("Release version 3"),
        "{text}"
    );
    assert!(part(&text, "Last results").contains("tester@beta to lead@alpha"));
}

/// It is made while the daemon can do nothing else.
#[test]
fn it_takes_no_longer_for_a_long_history() {
    let (mut a, _) = pair();
    let task = say(&mut a.engine, None, "one@alpha", "The oldest task", 1_000);
    let first = a.engine.versions().seen(key(2).id());
    let mut entries = Vec::new();
    for n in 1..=5_000 {
        let message = Event::Message(Message {
            from: Sender::Agent("two".parse().unwrap()),
            to: "gone@alpha".parse().unwrap(),
            machine: key(1).id(),
            team: None,
            text: "word ".repeat(100),
            attachments: vec![],
            reply_to: None,
            hops: 0,
        });
        entries.push(forge(2, first + n, 2_000 + n, &message));
    }
    a.engine.receive(entries, 10_000).unwrap();
    let start = std::time::Instant::now();
    let text = told(&a.engine);
    assert!(start.elapsed().as_secs() < 3);
    // It is still on its way, so it is found however old it is.
    assert!(a.engine.state(task).is_some());
    assert!(text.contains("| The oldest task"), "{text}");
    assert!(text.contains("only entries since"));
}
