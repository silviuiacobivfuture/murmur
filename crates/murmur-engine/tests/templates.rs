//! Templates in the log: kept, shared among the Human's machines, and never more than
//! texts and wishes.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::{
    forged::{Dice, claim, shuffled},
    office::{office, talk},
    teams::{accept, why, yes},
    *,
};
use murmur_core::Policy;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    ApprovalOf, Author, Change, Event, MAX_TEMPLATES, MemberRoles, Packed, TeamPatch, TeamRole,
    Template,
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
    for (index, info) in a.templates().into_iter().enumerate() {
        let template = info.template;
        for text in [&template.about, &template.purpose, &template.done] {
            assert!(!text.is_empty(), "{}", template.name);
        }
        assert!(template.roles.iter().all(|place| !place.hint.is_empty()));
        let team: murmur_core::Label = format!("team-{index}").parse().unwrap();
        let wishes = a
            .use_template(Author::Human, team.clone(), &template.name, 1_000)
            .unwrap();
        let expected = 1 + usize::from(template.wishes.tasks);
        assert_eq!(wishes.len(), expected, "{}", template.name);
        let settings = a.team_settings(&team).unwrap();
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
    let wishes = a
        .use_template(by(), "shop".parse().unwrap(), &build, 1_000)
        .unwrap();
    for agent in ["one@alpha", "two@beta"] {
        a.set_team("shop".parse().unwrap(), agent.parse().unwrap(), true, 1_000)
            .unwrap();
    }
    sync(a, b);
    let asked = a.changes();
    assert_eq!(asked.len(), 2);
    assert!(asked.iter().all(|one| one.why.contains("template build")));
    assert_eq!(why(b, "one@alpha", "two@beta"), "ask default");
    accept(a, wishes[0]).unwrap();
    sync(a, b);
    assert_eq!(why(b, "one@alpha", "two@beta"), "auto team shop");
    // A team that is there keeps its texts.
    let again = a.use_template(by(), "shop".parse().unwrap(), &build, 1_000);
    assert_eq!(code(again), "team.name_taken");
    let unknown = "nothing".parse().unwrap();
    let missing = a.use_template(by(), "crew".parse().unwrap(), &unknown, 1_000);
    assert_eq!(code(missing), "template.unknown");
    assert_eq!(a.teams().len(), 1);
}

#[test]
fn what_is_saved_from_a_team_names_nobody() {
    let (mut a, mut b) = pair();
    let (a, b) = (&mut a.engine, &mut b.engine);
    sync(a, b);
    let shop = || "shop".parse::<murmur_core::Label>().unwrap();
    for agent in ["one@alpha", "two@beta"] {
        a.set_team(shop(), agent.parse().unwrap(), true, 1_000)
            .unwrap();
    }
    let patch = TeamPatch {
        purpose: Some("Sell books.".into()),
        roles: vec![MemberRoles {
            agent: teams::at(2, "two"),
            roles: vec![TeamRole::Reviewer],
        }],
        ..TeamPatch::default()
    };
    a.set_team_fields(Author::Human, shop(), patch, 1_000)
        .unwrap();
    let approval = Change::Approval {
        of: ApprovalOf::Team(shop()),
        policy: Some(Policy::Auto),
    };
    yes(a, approval);
    let project = Change::Project {
        team: shop(),
        project: shop::project(),
        key: "SHOP".into(),
        on: true,
        review: None,
    };
    yes(a, project);
    let saved = a
        .template_of(&shop(), "books".parse().unwrap(), "For books".into())
        .unwrap();
    let counts: Vec<_> = saved
        .roles
        .iter()
        .map(|one| (one.role, one.count))
        .collect();
    assert_eq!(counts, [(TeamRole::Worker, 1), (TeamRole::Reviewer, 1)]);
    let text = serde_json::to_string(&saved).unwrap();
    for word in [
        "one@", "\"one\"", "two", "alpha", "beta", "SHOP", "1111", "auto", "shop",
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

/// Agents take what the Human wrote about a team for their words. So a text that an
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
        let team: murmur_core::Label = format!("team-{name}").parse().unwrap();
        a.use_template(by, team.clone(), &name.parse().unwrap(), 1_000)
            .unwrap();
        a.team_settings(&team).unwrap().rules.by
    };
    assert_eq!(use_it("own", Author::Human), Some(Author::Human));
    assert_eq!(use_it("build", Author::Human), Some(Author::Human));
    assert_eq!(use_it("made", Author::Human), Some(Author::Somebody));
    // What an agent wrote in a team does not become theirs either.
    let saved = |a: &Engine, team: &str| {
        let team = team.parse().unwrap();
        let name = "again".parse().unwrap();
        a.template_of(&team, name, String::new()).unwrap().by_human
    };
    assert!(saved(a, "team-own"));
    assert!(!saved(a, "team-made"));
}
