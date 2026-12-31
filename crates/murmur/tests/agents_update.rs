//! What an agent cannot decide about versions.
#![allow(clippy::unwrap_used)]

use std::process::{Command, Stdio};

/// Nothing is installed before the Human says so, also no older version. What they
/// type after `/murmur` in Claude Code comes without its mark.
#[test]
fn an_agent_does_not_update() {
    let home = tempfile::tempdir().unwrap();
    let run = |arguments: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_murmur"));
        command.args(arguments).stdin(Stdio::null());
        command.env("CLAUDECODE", "1").env("HOME", home.path());
        command.env("XDG_DATA_HOME", home.path().join("data"));
        command.env("MURMUR_SOCKET", home.path().join("daemon.sock"));
        command.env("MURMUR_SILENT", "1");
        let output = command.output().unwrap();
        assert!(!output.status.success(), "{arguments:?}");
        String::from_utf8(output.stderr).unwrap()
    };
    for arguments in [
        &["update"][..],
        &["update", "--version", "0.1.0"],
        &["update", "--rollback"],
        &["update", "--everywhere"],
        &["update", "--machine", "desk"],
        &["update", "--skip"],
    ] {
        let error = run(arguments);
        assert!(
            error.contains("error[cli.by_hand]"),
            "{arguments:?}: {error}"
        );
    }
    // The daemon starts this one after the Human said yes, also if it was itself
    // started inside Claude Code. It goes on to where cargo's program is refused.
    let error = run(&["update", "--asked"]);
    assert!(error.contains("error[update.build_folder]"), "{error}");
}
