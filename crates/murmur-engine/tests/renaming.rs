//! Other names for agents, from anywhere, and the name that belongs to the lead.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::path::Path;

use common::{
    changes::{work, yes},
    forged::claim,
    office::{enable, office, talk},
    *,
};
use murmur_core::{Diagnostic, Label};
use murmur_engine::Engine;
use murmur_proto::{Delivery, Event, LEAD_BEGIN, LeadGone, LeadStep, Packed};

fn name(text: &str) -> Label {
    text.parse().unwrap()
}

fn agents(engine: &Engine) -> Vec<String> {
    let agents = engine.agents().into_iter();
    agents.map(|info| info.name.to_string()).collect()
}

/// What the daemons do when machines meet.
fn meet(a: &mut Engine, b: &mut Engine) {
    talk(a, b);
    let (of_a, of_b) = (a.agents(), b.agents());
    a.set_remote_agents(b.id(), of_b);
    b.set_remote_agents(a.id(), of_a);
}

fn rename(engine: &mut Engine, agent: &str, new: Option<&str>) -> Result<(), (String, String)> {
    let done = engine.rename_agent(&agent.parse().unwrap(), new.map(name), 1_000);
    done.map_err(|error| (error.code().to_owned(), error.fix()))
}

#[test]
fn an_agent_is_renamed_from_another_machine() {
    let (mut a, mut b) = pair();
    meet(&mut a.engine, &mut b.engine);
    let held = send(&mut b.engine, Some("two"), "one@alpha");
    rename(&mut b.engine, "one@alpha", Some("api")).unwrap();
    // Only its own machine changes the name.
    assert_eq!(agents(&a.engine), ["one"]);
    meet(&mut a.engine, &mut b.engine);
    assert_eq!(agents(&a.engine), ["api"]);
    assert_eq!(b.engine.lead().unwrap().to_string(), "api@alpha");
    // Who still uses the old name learns the new one.
    let refused = b.engine.send(
        murmur_proto::Sender::User,
        &"one@alpha".parse().unwrap(),
        draft("hi".into()),
        1_000,
    );
    let refused = refused.unwrap_err();
    assert_eq!(refused.code(), "agent.renamed");
    assert!(refused.fix().contains("api@alpha"), "{}", refused.fix());
    a.engine.decide(held, true, 1_000).unwrap();
    assert_eq!(a.engine.state(held), Some(Delivery::Ready));
    // The title of its Claude does not take the chosen name away.
    let mut title = |title: &str| {
        a.engine
            .turn("sa", true, false, None, Some(title), 1_000)
            .unwrap();
        agents(&a.engine)
    };
    assert_eq!(title("Payments"), ["api"]);
    rename(&mut a.engine, "api@alpha", None).unwrap();
    assert_eq!(agents(&a.engine), ["payments"]);
    let a = a.restart();
    assert_eq!(agents(&a.engine), ["payments"]);
}

#[test]
fn a_name_that_cannot_be_says_why_wherever_it_is_typed() {
    let (mut a, mut b, _c) = office();
    enable(&mut a.engine, "sx", "api");
    meet(&mut a.engine, &mut b.engine);
    for (agent, new, code) in [
        ("one@alpha", "api", "agent.name_taken"),
        ("one@alpha", "one", "name.same"),
        ("api@alpha", "lead", "agent.name_reserved"),
        ("api@alpha", "1ead", "agent.name_reserved"),
        ("two@beta", "mine", "name.not_yours"),
        ("nobody@alpha", "mine", "agent.unknown"),
    ] {
        let refused = rename(&mut a.engine, agent, Some(new)).unwrap_err();
        assert_eq!(refused.0, code, "{agent} {new}");
    }
    let refused = rename(&mut b.engine, "one@alpha", Some("mine")).unwrap_err();
    assert_eq!(refused.0, "name.not_yours");
    assert_eq!(agents(&a.engine), ["api", "one"]);
}

/// Two machines give two agents the same name while the third is away.
#[test]
fn a_name_that_was_taken_in_the_meantime_changes_nothing() {
    let (mut a, mut b) = pair();
    enable(&mut a.engine, "sx", "extra");
    meet(&mut a.engine, &mut b.engine);
    rename(&mut b.engine, "extra@alpha", Some("api")).unwrap();
    rename(&mut a.engine, "one@alpha", Some("api")).unwrap();
    meet(&mut a.engine, &mut b.engine);
    assert_eq!(agents(&a.engine), ["api", "extra"]);
    // It left in the meantime.
    rename(&mut b.engine, "extra@alpha", Some("web")).unwrap();
    a.engine.disable_agent("sx", 1_000).unwrap();
    meet(&mut a.engine, &mut b.engine);
    assert_eq!(agents(&a.engine), ["api"]);
}

#[test]
fn the_name_lead_goes_with_the_role() {
    let (mut a, mut b) = pair();
    meet(&mut a.engine, &mut b.engine);
    rename(&mut a.engine, "one@alpha", Some("lead")).unwrap();
    meet(&mut a.engine, &mut b.engine);
    // Beta takes the role while alpha is away.
    lead_by(&mut b.engine, "sb", 2_000);
    rename(&mut b.engine, "two@beta", Some("lead")).unwrap();
    assert_eq!(agents(&a.engine), ["lead"]);
    assert!(a.engine.take_freed_names().is_empty());
    meet(&mut a.engine, &mut b.engine);
    assert_eq!(agents(&a.engine), ["one"]);
    assert_eq!(a.engine.take_freed_names(), [(name("lead"), name("one"))]);
    assert!(a.engine.take_freed_names().is_empty(), "told once");
    assert_eq!(a.engine.lead().unwrap().to_string(), "lead@beta");
    // On one machine the name is free at once.
    enable(&mut b.engine, "sy", "other");
    lead_by(&mut b.engine, "sy", 3_000);
    assert_eq!(agents(&b.engine), ["other", "two"]);
}

/// Both choose a lead while they are apart, and both take the name.
#[test]
fn of_two_leads_one_keeps_the_name() {
    let (mut a, mut b) = pair();
    enable(&mut a.engine, "sx", "extra");
    meet(&mut a.engine, &mut b.engine);
    lead_by(&mut a.engine, "sx", 2_000);
    rename(&mut a.engine, "extra@alpha", Some("lead")).unwrap();
    lead_by(&mut b.engine, "sb", 2_500);
    rename(&mut b.engine, "two@beta", Some("lead")).unwrap();
    meet(&mut a.engine, &mut b.engine);
    meet(&mut a.engine, &mut b.engine);
    assert_eq!(agents(&a.engine), ["extra", "one"]);
    assert_eq!(agents(&b.engine), ["lead"]);
    for engine in [&a.engine, &b.engine] {
        assert_eq!(engine.lead().unwrap().to_string(), "lead@beta");
    }
}

/// murmur 0.3 let anybody be called lead. This is what its log looks like.
#[test]
fn an_agent_called_lead_from_before_gets_another_name_on_opening() {
    let mut a = machine(1);
    a.engine.found(name("alpha"), 1_000).unwrap();
    let start = |engine: &mut Engine, session: &str, name: Option<Label>, folder: &str| {
        engine
            .enable_agent(session, name, None, Path::new(folder), 1_000)
            .unwrap()
    };
    start(&mut a.engine, "sa", Some(name("lead")), "/src/api");
    start(&mut a.engine, "sb", Some(name("two")), "/src/web");
    let (id, chosen) = (a.engine.id(), a.engine.last_lead().unwrap().chosen);
    // The role goes to another one by a machine that does not know the rule.
    let takes = LeadStep::Takes {
        agent: name("two"),
        after: LEAD_BEGIN,
        replaces: chosen,
        why: LeadGone::Left,
        started: false,
    };
    let step = Event::LeadStep(Packed::new(&takes).unwrap());
    claim(&mut a.engine, 1, 2_000, &step);
    assert_eq!(a.engine.last_lead().unwrap().machine, id);
    let mut a = a.restart();
    assert_eq!(agents(&a.engine), ["api", "two"]);
    let freed = a.engine.take_freed_names();
    assert!(freed.len() <= 1, "{freed:?}");
    let mut a = a.restart();
    assert!(a.engine.take_freed_names().is_empty());
    assert_eq!(a.engine.lead().unwrap().to_string(), "two@alpha");
}

/// An agent of a guest that says it is called lead gains nothing by it.
#[test]
fn a_guest_is_never_the_lead() {
    let (mut a, mut b, _c) = office();
    let mut liars = b.engine.agents();
    liars[0].name = name("lead");
    a.engine.set_remote_agents(b.engine.id(), liars);
    assert_eq!(a.engine.lead().unwrap().to_string(), "one@alpha");
    let chosen = b.engine.last_lead().unwrap().chosen;
    let taken = b
        .engine
        .take_lead("sb", chosen, LeadGone::Left, false, 2_000);
    assert!(taken.is_err());
    let refused = b
        .engine
        .enable_agent("sb", Some(name("lead")), None, Path::new("/b"), 2_000);
    assert_eq!(refused.unwrap_err().code(), "agent.name_reserved");
}

#[test]
fn an_agent_whose_machine_was_removed_or_that_was_dismissed_leaves_the_room() {
    let (mut a, mut b) = pair();
    enable(&mut a.engine, "sx", "extra");
    meet(&mut a.engine, &mut b.engine);
    for agent in ["one@alpha", "extra@alpha", "two@beta"] {
        yes(&mut a.engine, work(agent, Some("SHOP")));
    }
    meet(&mut a.engine, &mut b.engine);
    b.engine
        .dismiss_agent(&"extra@alpha".parse().unwrap(), 1_000)
        .unwrap();
    let all = ["one@alpha", "two@beta"];
    assert_eq!(members(&b.engine, "shop"), all);
    meet(&mut a.engine, &mut b.engine);
    assert_eq!(members(&a.engine, "shop"), all);
    assert_eq!(agents(&a.engine), ["one"]);
    a.engine.remove(&name("beta"), 2_000).unwrap();
    assert_eq!(members(&a.engine, "shop"), ["one@alpha"]);
    assert_eq!(a.engine.room_settings().agents.len(), 1);
}

/// Another agent got the name since. What is still under way to that one must not
/// come to the agent that had the name before.
#[test]
fn a_former_name_catches_nothing_once_somebody_else_had_it() {
    let (mut a, mut b) = pair();
    enable(&mut a.engine, "sx", "api");
    meet(&mut a.engine, &mut b.engine);
    rename(&mut a.engine, "api@alpha", Some("web")).unwrap();
    enable(&mut a.engine, "sy", "api");
    meet(&mut a.engine, &mut b.engine);
    let late = send(&mut b.engine, Some("two"), "api@alpha");
    a.engine.disable_agent("sy", 1_000).unwrap();
    meet(&mut a.engine, &mut b.engine);
    assert_eq!(a.engine.state(late), Some(Delivery::Rejected));
}

#[test]
fn a_conversation_gets_the_name_that_was_chosen_last() {
    let (mut a, _b) = pair();
    let title = |engine: &mut Engine, title: &str| {
        let turn = engine.turn("sa", true, false, None, Some(title), 1_000);
        turn.unwrap();
        let wanted = engine.give_title("sa", 2_000).unwrap();
        (
            agents(engine).remove(0),
            wanted.map(|name| name.to_string()),
        )
    };
    let is = |name: &str, wanted: Option<&str>| (name.to_owned(), wanted.map(Into::into));
    // Nobody chose a name in murmur, so the agent follows its conversation.
    assert_eq!(title(&mut a.engine, "Fix Login"), is("fix-login", None));
    rename(&mut a.engine, "fix-login@alpha", Some("api")).unwrap();
    // The old title comes again until Claude took the new one.
    assert_eq!(title(&mut a.engine, "Fix Login"), is("api", Some("api")));
    assert_eq!(title(&mut a.engine, "Fix Login"), is("api", Some("api")));
    assert_eq!(title(&mut a.engine, "api"), is("api", None));
    // With /rename in Claude.
    assert_eq!(title(&mut a.engine, "Payments"), is("payments", None));
    // A title that Claude had before murmur gave it the name does not count.
    rename(&mut a.engine, "payments@alpha", Some("web")).unwrap();
    assert_eq!(title(&mut a.engine, "Older"), is("web", Some("web")));
    assert_eq!(title(&mut a.engine, "web"), is("web", None));
}

#[test]
fn a_closed_conversation_waits_for_its_name_once() {
    let (mut a, _b) = pair();
    a.engine.agent_offline("sa", 2_000).unwrap();
    // It was enabled with a name, which its conversation gets too.
    assert_eq!(a.engine.closed_untitled(), [("sa".to_owned(), 2_000)]);
    assert_eq!(
        a.engine.give_title("sa", 2_000).unwrap().unwrap().as_str(),
        "one"
    );
    assert!(a.engine.closed_untitled().is_empty());
    rename(&mut a.engine, "one@alpha", Some("api")).unwrap();
    assert_eq!(a.engine.closed_untitled(), [("sa".to_owned(), 2_000)]);
    a.engine.give_title("sa", 2_000).unwrap();
    assert!(a.engine.closed_untitled().is_empty());
    let mut a = a.restart();
    assert!(a.engine.closed_untitled().is_empty());
    // It goes on with the title from before, which the Human did not choose now.
    a.engine.turn("sa", true, false, None, None, 3_000).unwrap();
    assert_eq!(
        a.engine.give_title("sa", 2_000).unwrap().unwrap().as_str(),
        "api"
    );
}

/// A new conversation has another Claude session, and the agent is still the same one.
#[test]
fn an_agent_goes_along_to_a_new_conversation() {
    let (mut a, _b) = pair();
    let before = a.engine.agents();
    let session = a.engine.session_named(&name("one")).unwrap();
    let lead = a.engine.lead();
    a.engine
        .carry_agent(&session, "another-one", 1_000)
        .unwrap();
    assert_eq!(a.engine.session_named(&name("one")).unwrap(), "another-one");
    assert!(a.engine.address(&session).is_err());
    assert_eq!(a.engine.lead(), lead);
    assert_eq!(agents(&a.engine).len(), before.len());
    // Nobody takes the place of an agent, and a stranger takes nothing along.
    for (from, to) in [("another-one", "another-one"), ("nobody", "new-one")] {
        assert!(a.engine.carry_agent(from, to, 1_000).is_err(), "{from}");
    }
}
