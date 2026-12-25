//! A made-up `tailscale` program for the tests.

use std::process::Command;

use crate::Client;

/// A stand-in for the client, which runs `body` with its arguments.
pub async fn with<T>(body: &str, ask: impl AsyncFnOnce(Client) -> T) -> T {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("tailscale");
    // Written by another process: while this one has a file open for writing,
    // a program that another test starts would hold it open too.
    let write = r#"printf '#!/bin/sh\n%s\n' "$2" > "$1" && chmod 700 "$1""#;
    let wrote = Command::new("sh")
        .args(["-c", write, "sh"])
        .args([path.as_os_str(), body.as_ref()])
        .status();
    assert!(wrote.unwrap().success());
    ask(Client::with_program(path)).await
}
