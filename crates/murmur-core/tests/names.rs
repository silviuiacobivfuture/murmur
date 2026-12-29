//! `names.txt` has one case in each line. `crates/murmur-web/tests/names.mjs`
//! runs the same ones through the function of the page.
#![allow(clippy::unwrap_used, clippy::panic)]

use murmur_core::{
    Diagnostic, Label, NameCheck, Named, free_name, is_murmurs, is_reserved, known_name,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    what: String,
    typed: String,
    #[serde(default)]
    taken: Vec<Label>,
    now: Option<Label>,
    #[serde(default)]
    leads: bool,
    /// Left out if the name is accepted.
    code: Option<String>,
    /// The name that comes out, or else the one that is proposed.
    name: Option<Label>,
    says: Option<String>,
}

fn named(word: &str) -> Named {
    let all = [
        Named::Agent,
        Named::Machine,
        Named::Room,
        Named::Team,
        Named::Human,
        Named::Net,
        Named::Phone,
        Named::Template,
    ];
    let found = all.into_iter().find(|what| what.word() == word);
    found.unwrap_or_else(|| panic!("{word}"))
}

#[test]
fn every_case_ends_as_it_says() {
    let mut codes = std::collections::BTreeSet::new();
    for line in include_str!("names.txt").lines() {
        let case: Case = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
        let mut check = NameCheck::new(named(&case.what))
            .taken(&case.taken)
            .leads(case.leads);
        if let Some(now) = &case.now {
            check = check.now(now);
        }
        let (code, name, says) = match check.check(&case.typed) {
            Ok(name) => (None, Some(name), None),
            Err(error) => {
                assert!(!error.why().is_empty() && !error.fix().is_empty());
                let (code, says) = (error.code().to_owned(), error.to_string());
                (Some(code), error.free, Some(says))
            }
        };
        codes.extend(code.clone());
        assert_eq!(
            (&code, &name, &says),
            (&case.code, &case.name, &case.says),
            "{line}"
        );
        if let Some(name) = name.filter(|_| code.is_some()) {
            let free = check.check(name.as_str());
            assert_eq!(free.as_ref(), Ok(&name), "the proposal is refused: {line}");
        }
    }
    assert_eq!(codes.len(), 15, "{codes:?}");
}

#[test]
fn numbers_fit_into_long_names_too() {
    let long = "a".repeat(63);
    let first: Label = long.parse().unwrap();
    let second = free_name(&long, |name| *name == first).unwrap();
    assert_eq!(second.as_str(), format!("{}-2", "a".repeat(61)));
    assert_eq!(free_name("", |_| false), None);
}

#[test]
fn only_what_reads_as_murmur_is_its_name() {
    for name in [
        "murmur", "Murmur", "mur-mur", "rnurmur", "murrnur", "rnurrnur",
    ] {
        assert!(is_murmurs(name), "{name}");
    }
    for name in ["murmur-2", "murmurs", "team-murmur", "murm", "api"] {
        assert!(!is_murmurs(name), "{name}");
    }
    // What has it from before can still be named.
    assert_eq!(
        known_name(Named::Team, "@murmur").unwrap().as_str(),
        "murmur"
    );
    assert!(known_name(Named::Team, "Murmur").is_err());
}

#[test]
fn only_what_reads_as_the_role_is_reserved() {
    for name in ["lead", "LEAD", "1ead", "l3ad", "le-ad", "0rchestrator"] {
        assert!(is_reserved(name), "{name}");
    }
    for name in ["lead-2", "leader", "leads", "team-lead", "api"] {
        assert!(!is_reserved(name), "{name}");
    }
}
