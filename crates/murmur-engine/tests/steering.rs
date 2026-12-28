//! What the Human sees before deciding, and how they steer agents.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::*;
use murmur_engine::{Draft, Engine, EngineError};
use murmur_proto::{Delivery, EntryId, Event, Reason, Sender};

fn write(engine: &mut Engine, from: Option<&str>, to: &str, draft: Draft) -> EntryId {
    let from = from.map_or(Sender::User, |name| Sender::Agent(name.parse().unwrap()));
    engine
        .send(from, &to.parse().unwrap(), draft, 1_000)
        .unwrap()[0]
        .id
}

fn task(together: bool) -> Draft {
    Draft {
        text: "Release it".into(),
        together,
        ..Draft::default()
    }
}

/// Hands an agent everything that is ready, and returns the texts.
fn read(engine: &mut Engine, session: &str) -> Vec<String> {
    let items = engine.ready(session, false).unwrap();
    let ids: Vec<_> = items.iter().map(|item| item.id).collect();
    engine.delivered(session, &ids, 1_000).unwrap();
    let text = |event| match event {
        Event::Message(message) => message.text,
        other => panic!("unexpected {other:?}"),
    };
    items.into_iter().map(|item| text(item.event)).collect()
}

#[test]
fn an_approval_says_why_and_what_follows_on_every_machine() {
    let (mut a, mut b) = pair();
    let draft = Draft {
        text: "May I deploy?".into(),
        why: "the fix is urgent".into(),
        next: "two deploys, then reports back".into(),
        ..Draft::default()
    };
    write(&mut a.engine, Some("one"), "two@beta", draft);
    sync(&mut a.engine, &mut b.engine);
    let expected = Reason {
        why: "the fix is urgent".into(),
        next: "two deploys, then reports back".into(),
        task: None,
        together: false,
    };
    let b = b.restart();
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.approvals()[0].reason, Some(expected.clone()));
        let history = engine.history(None, 50).unwrap();
        assert!(
            !history
                .iter()
                .any(|i| matches!(i.event, Event::Reason { .. }))
        );
    }
}

#[test]
fn agents_work_together_on_what_the_user_allowed_and_on_nothing_else() {
    let (mut a, mut b) = pair();
    write(&mut a.engine, None, "one@alpha", task(true));
    read(&mut a.engine, "sa");
    let asked = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(asked), Some(Delivery::Ready));
    // The teammate may answer, because it works on the same task now.
    read(&mut b.engine, "sb");
    let answered = send(&mut b.engine, Some("two"), "one@alpha");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(answered), Some(Delivery::Ready));
    read(&mut a.engine, "sa");

    // The next task has the switch off.
    write(&mut a.engine, None, "one@alpha", task(false));
    read(&mut a.engine, "sa");
    let asked = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(asked), Some(Delivery::AwaitingApproval));

    // So has whatever the Human types in Claude itself.
    write(&mut a.engine, None, "one@alpha", task(true));
    read(&mut a.engine, "sa");
    a.engine.turn("sa", true, true, None, None, 1_000).unwrap();
    let asked = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(asked), Some(Delivery::AwaitingApproval));
}

/// Otherwise an agent could ask something harmless to be allowed more.
#[test]
fn an_answer_to_a_question_allows_nothing_new() {
    let (mut a, mut b) = pair();
    write(&mut a.engine, None, "one@alpha", task(false));
    read(&mut a.engine, "sa");
    let part = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    b.engine.decide(part, true, 1_000).unwrap();
    read(&mut b.engine, "sb");
    let question = b.engine.ask_human("sb", "Tabs?", "", vec![], 1_000);
    let answer = Draft {
        reply_to: Some(question.unwrap()),
        ..task(true)
    };
    write(&mut b.engine, None, "two@beta", answer);
    read(&mut b.engine, "sb");
    let asked = send(&mut b.engine, Some("two"), "one@alpha");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(asked), Some(Delivery::AwaitingApproval));
}

#[test]
fn a_task_does_not_override_blocking_or_the_inbox() {
    use murmur_core::Policy::{Block, Inbox};
    for (policy, state) in [(Block, Delivery::Rejected), (Inbox, Delivery::Received)] {
        let (mut a, mut b) = pair();
        let scope = murmur_proto::Scope::Machine("beta".parse().unwrap());
        b.engine.set_policy(&scope, Some(policy), 1_000).unwrap();
        write(&mut a.engine, None, "one@alpha", task(true));
        read(&mut a.engine, "sa");
        let asked = send(&mut a.engine, Some("one"), "two@beta");
        sync(&mut a.engine, &mut b.engine);
        assert_eq!(b.engine.state(asked), Some(state));
    }
}

#[test]
fn a_machine_cannot_claim_a_task_it_never_got() {
    let (mut a, mut b) = pair();
    // For two on beta. Alpha has nothing to do with it.
    let task = write(&mut b.engine, None, "two@beta", task(true));
    sync(&mut a.engine, &mut b.engine);
    let next = a.engine.versions().seen(a.engine.id()) + 1;
    let message = EntryId {
        author: a.engine.id(),
        sequence: next + 1,
    };
    let reason = Reason {
        task: Some(task),
        ..Reason::default()
    };
    let to = "two@beta".parse().unwrap();
    let forged = murmur_proto::Message {
        from: Sender::Agent("one".parse().unwrap()),
        to,
        machine: b.engine.id(),
        team: None,
        text: "hi".into(),
        attachments: vec![],
        reply_to: None,
        hops: 0,
    };
    let entries = vec![
        forge(1, next, 1_000, &Event::Reason { message, reason }),
        forge(1, next + 1, 1_000, &Event::Message(forged)),
    ];
    assert_eq!(b.engine.receive(entries, 1_000).unwrap(), 2);
    assert_eq!(b.engine.state(message), Some(Delivery::AwaitingApproval));
}

#[test]
fn a_task_that_arrives_late_still_counts() {
    let (mut a, mut b) = pair();
    // The Human writes on beta. Alpha gets it, and its answer comes back to a
    // third machine before the task does.
    let mut c = machine(3);
    a.engine
        .admit(key(3).id(), "gamma".parse().unwrap(), 1_000)
        .unwrap();
    sync(&mut a.engine, &mut c.engine);
    sync(&mut a.engine, &mut b.engine);
    let name = Some("three".parse().unwrap());
    c.engine
        .enable_agent("sc", name, None, Path::new("/c"), 1_000)
        .unwrap();
    sync(&mut a.engine, &mut c.engine);
    write(&mut b.engine, None, "one@alpha", task(true));
    sync(&mut a.engine, &mut b.engine);
    read(&mut a.engine, "sa");
    let asked = send(&mut a.engine, Some("one"), "three@gamma");
    let own = a.engine.id();
    let all = a.engine.missing_from(c.engine.versions(), 100).unwrap();
    let (first, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|e| e.author == own);
    c.engine.receive(first, 1_000).unwrap();
    assert_eq!(c.engine.state(asked), Some(Delivery::AwaitingApproval));
    c.engine.receive(rest, 1_000).unwrap();
    assert_eq!(c.engine.state(asked), Some(Delivery::Ready));
}

#[test]
fn a_denied_agent_learns_why_and_an_allowed_one_gets_the_note() {
    let (mut a, mut b) = pair();
    let denied = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    b.engine
        .decide_with(denied, false, "Use the staging server.", 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(denied), Some(Delivery::Rejected));
    let told = read(&mut a.engine, "sa");
    assert_eq!(
        told,
        ["I did not allow your message to two@beta. Use the staging server."]
    );

    // From the other machine, and with instructions for the receiver.
    let allowed = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    a.engine
        .decide_with(allowed, true, "Be quick.", 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    let told = read(&mut b.engine, "sb");
    assert_eq!(told, ["hi", "About the message from one@alpha: Be quick."]);
}

#[test]
fn questions_wait_on_every_machine_until_the_user_answers() {
    let (mut a, mut b) = pair();
    let options = vec!["Yes".into(), " ".into(), "No".into()];
    let question = a
        .engine
        .ask_human("sa", "Delete the old data?", "it is 40 GB", options, 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    for engine in [&a.engine, &b.engine] {
        let open = engine.questions();
        assert_eq!(open.len(), 1);
        let Event::Question(asked) = &open[0].event else {
            panic!("not a question")
        };
        assert_eq!(asked.options, ["Yes", "No"]);
    }
    let answer = Draft {
        text: "Yes".into(),
        reply_to: Some(question),
        ..Draft::default()
    };
    write(&mut b.engine, None, "one@alpha", answer);
    sync(&mut a.engine, &mut b.engine);
    let a = &mut a.restart().engine;
    assert!(a.questions().is_empty() && b.engine.questions().is_empty());
    assert_eq!(read(a, "sa"), ["Yes"]);

    for _ in 0..20 {
        a.ask_human("sa", "?", "", vec![], 1_000).unwrap();
    }
    let one_more = a.ask_human("sa", "?", "", vec![], 1_000);
    assert_eq!(one_more, Err(EngineError::TooManyQuestions));
}

#[test]
fn an_answered_question_continues_the_task() {
    let (mut a, mut b) = pair();
    let first = write(&mut a.engine, None, "one@alpha", task(true));
    read(&mut a.engine, "sa");
    let question = a.engine.ask_human("sa", "Now?", "", vec![], 1_000).unwrap();
    let reply = Draft {
        text: "Yes".into(),
        reply_to: Some(question),
        ..Draft::default()
    };
    write(&mut a.engine, None, "one@alpha", reply);
    read(&mut a.engine, "sa");
    let asked = send(&mut a.engine, Some("one"), "two@beta");
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(b.engine.state(asked), Some(Delivery::Ready));
    assert!(a.engine.answer("sa", "Done.", 1_000).unwrap());
    let history = a.engine.history(None, 50).unwrap();
    let answer = history.iter().find_map(|item| match &item.event {
        Event::Answer(answer) => Some(answer.to),
        _ => None,
    });
    assert_eq!(answer, Some(first));
}

#[test]
fn there_is_one_orchestrator_and_any_machine_can_choose_it() {
    let (mut a, mut b) = pair();
    let who = |engine: &Engine| engine.orchestrator().map(|address| address.to_string());
    // The first one became it without being asked for.
    sync(&mut a.engine, &mut b.engine);
    let agents = a.engine.agents();
    let beta = b.engine.agents();
    let (alpha_id, beta_id) = (a.engine.id(), b.engine.id());
    a.engine.set_remote_agents(beta_id, beta);
    b.engine.set_remote_agents(alpha_id, agents);
    assert!(who(&a.engine).is_some());
    assert_eq!(who(&a.engine), who(&b.engine));

    for name in ["two@beta", "one@alpha"] {
        b.engine
            .set_orchestrator(&name.parse().unwrap(), 1_000)
            .unwrap();
        sync(&mut a.engine, &mut b.engine);
        assert_eq!(who(&a.engine).as_deref(), Some(name));
        assert_eq!(who(&b.engine).as_deref(), Some(name));
    }
    let unknown = b
        .engine
        .set_orchestrator(&"x@alpha".parse().unwrap(), 1_000);
    assert!(matches!(unknown, Err(EngineError::UnknownAgent(_))));

    // It keeps the role under a new name, and gives it up when it leaves.
    a.engine
        .turn("sa", true, false, None, Some("Planner"), 1_000)
        .unwrap();
    assert_eq!(who(&a.engine).as_deref(), Some("planner@alpha"));
    a.engine.disable_agent("sa", 1_000).unwrap();
    assert_eq!(who(&a.engine), None);
    a.engine
        .enable_agent("new", None, None, Path::new("/next"), 1_000)
        .unwrap();
    assert_eq!(who(&a.engine), None);
}

/// Who leads is up to the Human, so nobody follows by being enabled next.
#[test]
fn when_the_orchestrator_is_gone_nobody_takes_its_place() {
    let enable = |engine: &mut Engine, session: &str, name: Option<&str>| {
        let name = name.map(|name| name.parse().unwrap());
        let folder = Path::new("/src/one");
        engine.enable_agent(session, name, None, folder, 1_000)
    };
    let (mut a, mut b) = pair();
    sync(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.orchestrator().unwrap().to_string(), "one@alpha");
    a.engine.disable_agent("sa", 1_000).unwrap();
    enable(&mut a.engine, "sc", Some("three")).unwrap();
    enable(&mut b.engine, "sd", None).unwrap();
    // This one works in the same folder, which gave the first one its name.
    let same_folder = enable(&mut a.engine, "se", None).unwrap();
    assert_eq!(same_folder.to_string(), "one-2@alpha");
    let mut a = a.restart();
    let taken = enable(&mut a.engine, "sf", Some("one"));
    assert!(matches!(taken, Err(EngineError::NameTaken(_))));
    a.engine
        .turn("se", true, false, None, Some("One"), 1_000)
        .unwrap();
    sync(&mut a.engine, &mut b.engine);
    let here = a.engine.agents();
    b.engine.set_remote_agents(a.engine.id(), here);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.orchestrator(), None);
        assert_eq!(engine.lead().unwrap().agent.as_str(), "one");
    }

    // The same Claude is still the one that the Human chose.
    enable(&mut a.engine, "sa", Some("one")).unwrap();
    assert_eq!(a.engine.orchestrator().unwrap().to_string(), "one@alpha");
    a.engine.disable_agent("sa", 1_000).unwrap();
    let three = "three@alpha".parse().unwrap();
    a.engine.set_orchestrator(&three, 1_000).unwrap();
    enable(&mut a.engine, "sf", Some("one")).unwrap();
    assert_eq!(a.engine.orchestrator(), Some(three));
}
