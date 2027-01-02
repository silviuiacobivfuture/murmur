#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use super::*;

#[test]
fn every_state_says_what_why_and_what_to_do() {
    let mut names = BTreeSet::new();
    for state in SetupState::ALL {
        let words = state.words();
        assert!(!words.what.is_empty(), "{state:?}");
        // What is fine needs nothing.
        assert_eq!(words.why.is_empty(), words.fix.is_empty(), "{state:?}");
        if state.level() == LogLevel::Warning {
            assert!(!words.fix.is_empty(), "{state:?}");
        }
        for text in [words.what, words.why, words.fix] {
            for sentence in text.split_inclusive(". ") {
                let count = sentence.split_whitespace().count();
                assert!(count <= 20, "{count}: {sentence}");
            }
        }
        let name = serde_json::to_string(&state).unwrap();
        assert_eq!(serde_json::from_str::<SetupState>(&name).unwrap(), state);
        assert_eq!(SetupState::named(&state.name()), Some(state));
        assert!(names.insert(name));
    }
}

#[test]
fn a_name_that_nobody_gave_is_no_state() {
    for name in ["", "on_net ", "OnNet", "password: hunter2"] {
        assert_eq!(SetupState::named(name), None, "{name}");
    }
}

#[test]
fn what_tailscale_says_leads_to_one_state() {
    for (code, state, expected) in [
        ("tailnet.not_installed", "", Some(SetupState::NoTailscale)),
        ("tailnet.service_down", "", Some(SetupState::TailscaleDown)),
        ("tailnet.timed_out", "", Some(SetupState::TailscaleDown)),
        (
            "tailnet.not_connected",
            "NeedsLogin",
            Some(SetupState::SignedOut),
        ),
        (
            "tailnet.not_connected",
            "Stopped",
            Some(SetupState::TailscaleOff),
        ),
        (
            "tailnet.not_connected",
            "NeedsMachineAuth",
            Some(SetupState::WaitsForNet),
        ),
        (
            "tailnet.not_connected",
            "Starting",
            Some(SetupState::TailscaleDown),
        ),
        ("tailnet.denied", "", Some(SetupState::NoRights)),
        ("tailnet.unreadable", "", None),
    ] {
        assert_eq!(SetupState::of_net(code, state), expected, "{code} {state}");
    }
}
