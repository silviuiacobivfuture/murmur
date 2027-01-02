//! Runs each test of the page in Node that no other file here starts, so none is forgotten.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn files(kind: &str) -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let all = fs::read_dir(folder).unwrap();
    let all = all.map(|entry| entry.unwrap().path());
    let mut all: Vec<_> = all
        .filter(|path| path.extension().is_some_and(|one| one == kind))
        .collect();
    all.sort();
    all
}

#[test]
fn every_test_of_the_page_runs() {
    let started: String = files("rs")
        .iter()
        .map(|path| fs::read_to_string(path).unwrap())
        .collect();
    let mut failed = Vec::new();
    for path in files("mjs") {
        let name = format!("tests/{}", path.file_name().unwrap().to_str().unwrap());
        if started.contains(&format!("\"{name}\"")) {
            continue;
        }
        let run = Command::new("node")
            .arg(&name)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output();
        match run {
            Ok(output) if output.status.success() => {}
            Ok(output) => failed.push(format!(
                "{name}: {}",
                String::from_utf8_lossy(&output.stderr)
            )),
            // Building murmur does not need Node, but CI must not skip this.
            Err(error) if std::env::var_os("CI").is_none() => {
                eprintln!("skipped, because Node did not start: {error}");
                return;
            }
            Err(error) => panic!("Node did not start: {error}"),
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
