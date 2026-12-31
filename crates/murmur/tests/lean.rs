//! What Claude Code runs at every step of every agent stays small. Counts
//! threads and not time, so a busy machine changes nothing.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

#[test]
fn a_program_for_claude_starts_no_threads_that_it_does_not_need() {
    let folder = tempfile::tempdir().unwrap();
    let mut server = Command::new(env!("CARGO_BIN_EXE_murmur"))
        .arg("mcp")
        .env("HOME", folder.path())
        .env("XDG_RUNTIME_DIR", folder.path())
        .env("MURMUR_SOCKET", folder.path().join("none.sock"))
        .env("MURMUR_SILENT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let hello = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
    let mut input = server.stdin.take().unwrap();
    writeln!(input, "{hello}").unwrap();
    let mut answer = String::new();
    let mut output = BufReader::new(server.stdout.take().unwrap());
    output.read_line(&mut answer).unwrap();
    assert!(answer.contains("serverInfo"), "{answer}");
    let threads = fs::read_dir(format!("/proc/{}/task", server.id())).unwrap();
    let count = threads.count();
    drop(input);
    server.wait().unwrap();
    // One for the work, and those that wait for its input and output.
    assert!(count <= 3, "{count} threads");
}
