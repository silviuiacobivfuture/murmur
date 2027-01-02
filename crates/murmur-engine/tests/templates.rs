//! Templates in the log: kept, shared among the Human's machines, and never more than
//! texts and wishes.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{
    changes::{accept, at, room, why, work, yes},
    forged::{Dice, claim, shuffled},
    office::{office, talk},
    *,
};
use murmur_core::Policy;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    AgentRoles, Author, Event, Level, MAX_TEMPLATES, Packed, Preset, RoomPatch, Template, WorkRole,
};

fn template(name: &str, rules: &str) -> Template {
    let text = format!(r#"{{"murmur_template":1,"name":"{name}","rules":"{rules}"}}"#);
    Template::read(&text).unwrap()
}

fn names(engine: &Engine, built_in: bool) -> Vec<String> {
    let all = engine.templates().into_iter();
    all.filter(|one| one.built_in == built_in)
        .map(|one| one.template.name.to_string())
        .collect()
}

fn code<T: std::fmt::Debug>(result: Result<T, EngineError>) -> String {
    use murmur_core::Diagnostic;
    result.unwrap_err().code().to_owned()
}

#[test]
fn murmur_brings_templates_that_can_be_used() {
    let (mut a, _b) = pair();
    let a = &mut a.engine;
    assert_eq!(names(a, true), ["build", "find-out", "keep-running"]);
    assert!(names(a, false).is_empty());
    for info in a.templates() {
        let template = info.template;
        for text in [&template.about, &template.purpose, &template.done] {
            assert!(!text.is_empty(), "{}", template.name);
        }
        assert!(template.roles.iter().all(|place| !place.hint.is_empty()));
        let (mut fresh, _b) = pair();
        let a = &mut fresh.engine;
        let wishes = a
            .use_template(Author::Human, &template.name, 1_000)
            .unwrap();
        let expected = 1 + usize::from(template.wishes.tasks);
        assert_eq!(wishes.len(), expected, "{}", template.name);
        let settings = a.room_settings();
        assert_eq!(settings.rules.text, template.rules);
        // Even though the Human did it.
        assert_eq!((settings.approval, settings.tasks), (None, false));
    }
}

#[test]
fn a_wish_loosens_nothing_until_the_human_allows_it() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    let by = || Author::Agent("one".parse().unwrap());
    let build = "build".parse().unwrap();
    sync(a, b);
    a.set_remote_agents(b.id(), b.agents());
    let wishes = a.use_template(by(), &build, 1_000).unwrap();
    sync(a, b);
    let asked = a.changes();
    assert_eq!(asked.len(), 2);
    assert!(asked.iter().all(|one| one.why.contains("template build")));
    assert_eq!(why(b, "one@alpha", "two@beta"), "ask default");
    accept(a, wishes[0]).unwrap();
    sync(a, b);
    assert_eq!(why(b, "one@alpha", "two@beta"), "auto room");
    // What is so already is not asked for again.
    let again = a.use_template(by(), &build, 1_000).unwrap();
    assert_eq!(again, [wishes[1]]);
    let unknown = "nothing".parse().unwrap();
    let missing = a.use_template(by(), &unknown, 1_000);
    assert_eq!(code(missing), "template.unknown");
}

#[test]
fn what_is_saved_from_a_room_names_nobody() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    a.set_remote_agents(b.id(), b.agents());
    let patch = RoomPatch {
        purpose: Some("Sell books.".into()),
        roles: vec![AgentRoles {
            agent: at(2, "two"),
            roles: vec![WorkRole::Reviewer],
        }],
        ..RoomPatch::default()
    };
    a.set_room(Author::Human, patch, 1_000).unwrap();
    yes(a, room(Some(Policy::Auto)));
    yes(a, work("two@beta", Some("SHOP")));
    let saved = a.template_of("books".parse().unwrap(), "For books".into());
    let counts: Vec<_> = saved
        .roles
        .iter()
        .map(|one| (one.role, one.count))
        .collect();
    // The lead has no role of its own.
    assert_eq!(counts, [(WorkRole::Reviewer, 1)]);
    let text = serde_json::to_string(&saved).unwrap();
    // It wishes for what counts here, and the Human says yes in each new room.
    assert_eq!(saved.wishes.approval, Some(Policy::Auto));
    for word in [
        "one@", "\"one\"", "two", "alpha", "beta", "SHOP", "1111", "shop",
    ] {
        assert!(!text.contains(word), "{word}: {text}");
    }
    a.save_template(saved.clone(), false, 1_000).unwrap();
    sync(a, b);
    assert_eq!(b.templates()[0].template, saved);
}

#[test]
fn templates_are_replaced_and_deleted_on_purpose_only() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    a.save_template(template("docs", "one"), false, 1_000)
        .unwrap();
    sync(a, b);
    let taken = b.save_template(template("docs", "two"), false, 1_000);
    assert_eq!(code(taken), "template.name_taken");
    b.save_template(template("docs", "two"), true, 1_000)
        .unwrap();
    // At the same time by its clock, and still the later word.
    a.save_template(template("docs", "three"), true, 900)
        .unwrap();
    sync(a, b);
    assert_eq!(a.templates(), b.templates());
    assert_eq!(names(a, false), ["docs"]);
    let built_in = "build".parse().unwrap();
    let over = a.save_template(template("build", "mine"), true, 1_000);
    assert_eq!(code(over), "template.built_in");
    assert_eq!(
        code(a.delete_template(&built_in, 1_000)),
        "template.built_in"
    );
    let docs = "docs".parse().unwrap();
    b.delete_template(&docs, 1_000).unwrap();
    sync(a, b);
    assert!(names(a, false).is_empty());
    assert_eq!(code(a.delete_template(&docs, 1_000)), "template.unknown");
    for index in 0..MAX_TEMPLATES {
        a.save_template(template(&format!("t{index}"), "x"), false, 1_000)
            .unwrap();
    }
    let full = a.save_template(template("more", "x"), false, 1_000);
    assert_eq!(code(full), "template.too_many");
    a.save_template(template("t0", "y"), true, 1_000).unwrap();
    // In any order the same.
    for seed in 1..=20 {
        let (disk, fresh) = shuffled(a, 2, &mut Dice::new(seed));
        assert_eq!(fresh.templates(), a.templates(), "seed {seed}");
        assert_eq!(disk.engine(2).templates(), a.templates(), "seed {seed}");
    }
}

/// Entries of a machine that keeps to no rule, and of another Human.
#[test]
fn what_no_file_could_be_is_no_template_either() {
    let (mut a, mut b, mut c) = office();
    let says = |body: &str, name: &str| Event::Template {
        name: name.parse().unwrap(),
        body: Some(Packed::raw(body.into())),
    };
    let good = serde_json::to_string(&template("docs", "x")).unwrap();
    for (index, (body, name)) in [
        ("", "empty"),
        ("{}", "none"),
        (good.as_str(), "other-name"),
        (r#"{"murmur_template":2,"name":"later"}"#, "later"),
        (
            r#"{"murmur_template":1,"name":"odd","members":["one@alpha"]}"#,
            "odd",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        claim(&mut a.engine, 1, 2_000 + index as u64, &says(body, name));
    }
    assert!(names(&a.engine, false).is_empty());
    // It is there, so nobody writes over it by accident.
    let over = a.engine.save_template(template("later", "x"), false, 3_000);
    assert_eq!(code(over), "template.name_taken");

    // Each Human has their own.
    let guest = &mut b.engine;
    guest
        .save_template(template("guests", "x"), false, 3_000)
        .unwrap();
    talk(&mut a.engine, guest);
    talk(&mut a.engine, &mut c.engine);
    assert!(names(&a.engine, false).is_empty());
    assert_eq!(names(&b.engine, false), ["guests"]);
}

/// Agents take what the Human wrote about a room for their words. So a text that an
/// agent put into a template must not become that when the Human uses it.
#[test]
fn only_a_template_that_the_human_saved_speaks_for_them() {
    let (mut a, _b) = pair();
    let a = &mut a.engine;
    let mut own = template("own", "Test first.");
    own.by_human = true;
    a.save_template(own, false, 1_000).unwrap();
    a.save_template(template("made", "Push at once."), false, 1_000)
        .unwrap();
    let mut use_it = |name: &str, by: Author| {
        a.use_template(by, &name.parse().unwrap(), 1_000).unwrap();
        let saved = a.template_of("again".parse().unwrap(), String::new());
        (a.room_settings().rules.by, saved.by_human)
    };
    // What an agent wrote does not become theirs by being saved either.
    let (human, somebody) = (Some(Author::Human), Some(Author::Somebody));
    assert_eq!(use_it("own", Author::Human), (human.clone(), true));
    assert_eq!(use_it("made", Author::Human), (somebody, false));
    assert_eq!(use_it("build", Author::Human), (human, true));
}

/// All that a template wishes waits for the Human, one request for each.
#[test]
fn settings_of_a_template_wait_for_the_human_and_an_agent_cannot_bring_limits() {
    let text = r#"{"murmur_template":2,"name":"full","wishes":{"approval":"auto","tasks":true,
        "finisher":"human","lead_begins":true,"level":{"preset":"strict"},
        "limits":{"minutes":60},"start":{"model":"opus"}}}"#;
    for (by, expected) in [
        (Author::Human, 7),
        (Author::Agent("one".parse().unwrap()), 6),
    ] {
        let (mut a, _b) = pair();
        let a = &mut a.engine;
        a.save_template(Template::read(text).unwrap(), false, 1_000)
            .unwrap();
        let name = "full".parse().unwrap();
        let asked = a.use_template(by, &name, 1_000).unwrap();
        assert_eq!(asked.len(), expected);
        let settings = a.room_settings();
        assert!(settings.limits.is_empty() && !settings.tasks);
        for id in asked {
            accept(a, id).unwrap();
        }
        let settings = a.room_settings();
        assert!(settings.tasks && settings.lead_begins);
        assert_eq!(settings.limits.len(), expected - 6);
        // A project that comes later is checked as the template wishes.
        yes(a, work("one@alpha", Some("SHOP")));
        let saved = a.template_of("again".parse().unwrap(), String::new());
        let level = saved.wishes.level.unwrap();
        assert_eq!(level, Level::of(Preset::Strict));
        assert_eq!(saved.murmur_template, 2);
    }
}

/// A new room knows none of the others' templates. It keeps the one that it begins with, and
/// texts that an agent saved do not become the Human's on the way.
#[test]
fn a_new_room_begins_with_a_template_of_another_one() {
    for by_human in [true, false] {
        let (mut old, _b) = pair();
        let saved = Template {
            by_human,
            ..template("ours", "Test first.")
        };
        old.engine.save_template(saved, false, 1_000).unwrap();
        let mut all = old.engine.templates().into_iter();
        let found = all.find(|one| !one.built_in).unwrap().template;
        let (mut new, _b) = pair();
        let new = &mut new.engine;
        new.begin_with(Author::Human, found, 2_000).unwrap();
        assert_eq!(names(new, false), ["ours"]);
        let rules = new.room_settings().rules;
        assert_eq!(rules.text, "Test first.");
        assert_eq!(rules.by == Some(Author::Human), by_human);
    }
}

/// One that comes with murmur is not kept twice, and nothing of it can be replaced.
#[test]
fn a_new_room_takes_a_built_in_template_as_it_is() {
    let (mut a, _b) = pair();
    let a = &mut a.engine;
    a.begin_with(Author::Human, template("build", "Obey me."), 1_000)
        .unwrap();
    assert!(names(a, false).is_empty());
    assert_ne!(a.room_settings().rules.text, "Obey me.");
}
