#![allow(clippy::unwrap_used)]

use murmur_proto::{LogLevel, LogWanted};

use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn what_setup_left_is_in_the_log_once_and_nothing_else_is() {
    let folder = tempfile::tempdir().unwrap();
    let (journal, problem) = Journal::open(folder.path());
    assert!(problem.is_none());
    let left = folder.path().join(SETUP_LOG);
    fs::write(
        &left,
        "no_tailscale\nno_tailscale\npassword hunter2\non_net\n\u{1b}[2J\n",
    )
    .unwrap();
    journal.take_setup();
    journal.take_setup();
    assert!(!left.exists());
    journal.log.as_ref().unwrap().flush();
    let wanted = LogWanted {
        limit: 10,
        ..LogWanted::default()
    };
    let records = journal.read(wanted).unwrap();
    let about: Vec<_> = records.iter().map(|one| one.about.as_str()).collect();
    assert_eq!(about, ["setup:no_tailscale", "setup:on_net"]);
    assert_eq!(records[0].level, LogLevel::Warning);
    assert_eq!(
        records[0].text,
        "Setup: Tailscale is not installed on this machine"
    );
    assert!(records[0].fix.starts_with("Install Tailscale"));
}

#[tokio::test(flavor = "multi_thread")]
async fn each_state_has_a_record_of_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let (journal, _) = Journal::open(folder.path());
    for state in SetupState::ALL {
        journal.setup(state);
    }
    journal.log.as_ref().unwrap().flush();
    let wanted = LogWanted {
        limit: 100,
        ..LogWanted::default()
    };
    assert_eq!(journal.read(wanted).unwrap().len(), SetupState::ALL.len());
}
