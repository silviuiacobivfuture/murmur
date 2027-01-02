//! The keys that copy and paste, with the real program: what they tell, and how
//! a person finds out why they do nothing.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod apart;
mod sealed;

use std::{fs, io::Write, process::Stdio};

use sealed::{Home, PROGRAM, Running};

#[test]
fn a_test_says_which_keys_arrive_and_does_nothing_else() {
    let home = Home::new();
    fs::write(home.path(".config/i3/config"), "").unwrap();
    // Without keys there is nothing to test.
    let (worked, said) = home.murmur(&["hotkeys", "test"]);
    assert!(!worked && said.contains("murmur hotkeys install"), "{said}");
    home.ok(&["hotkeys", "install", "--copy", "Super+Alt+Shift+C"]);
    let shown = home.ok(&["hotkeys"]);
    let usual = "\n  murmur hotkeys install --copy Ctrl+Alt+Super+C\n";
    assert!(shown.contains(usual), "{shown}");
    assert!(shown.contains("`murmur hotkeys test`"), "{shown}");

    // What i3 runs for a key. There is no daemon and no clipboard here, so doing
    // more would fail.
    let test = home.test("60");
    for key in ["copy --notify", "copy --add --notify", "paste --notify"] {
        let said = home.ok(&key.split(' ').collect::<Vec<_>>());
        assert_eq!(said, "", "{key}");
    }
    home.ok(&["ui", "--toggle", "--notify"]);
    let output = test.wait_with_output().unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{said}");
    assert!(said.contains("received Alt+Shift+Super+C: Share"), "{said}");
    assert!(said.contains("All keys reach murmur"), "{said}");
    assert_eq!(home.notices(), "");

    // After the test they do their work again, and say why they cannot.
    assert!(!home.murmur(&["paste", "--notify"]).0);
    let notice = home.notices();
    assert!(
        notice.contains("murmur:") && notice.contains("Fix:"),
        "{notice}"
    );

    let test = home.test("1");
    let output = test.wait_with_output().unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(!output.status.success(), "{said}");
    for cause in [
        "No key reached",
        "1. You pressed other",
        "i3-msg reload",
        "Moonlight",
    ] {
        assert!(said.contains(cause), "{cause}: {said}");
    }
    assert!(!home.path("data/murmur/hotkeys-test").exists());
}

#[test]
fn each_press_says_what_it_did() {
    if !apart::is_outside() {
        return;
    }
    let mut home = Home::new();
    let Some(_screen) = home.screen(1100) else {
        return;
    };
    let _daemon = home.daemon();
    home.ok(&["clip", "copy", "a very secret plan, dear"]);
    home.notices();
    home.ok(&["paste", "--notify"]);
    let notice = home.notices();
    assert!(
        notice.contains("Now press Ctrl+V: text, 24 characters"),
        "{notice}"
    );
    assert!(!notice.contains("secret"), "{notice}");
    // What it just put there.
    let said = home.ok(&["copy", "--notify"]);
    assert!(said.contains("text, 24 characters"), "{said}");
    let notice = home.notices();
    assert!(
        notice.contains("Shared again: text, 24 characters"),
        "{notice}"
    );
    assert!(notice.contains("Nothing new was marked"), "{notice}");
    assert!(!notice.contains("secret"), "{notice}");

    home.human(&["config", "set", "notifications", "off"]);
    home.ok(&["copy", "--notify"]);
    home.ok(&["paste", "--notify"]);
    assert_eq!(home.notices(), "");
    // An error is told all the same.
    let mut xclip = home.seal(
        "xclip",
        &["-selection", "clipboard", "-i", "-t", "text/html"],
    );
    let xclip = xclip.stdin(Stdio::piped()).stdout(Stdio::null());
    let Ok(mut xclip) = xclip.stderr(Stdio::null()).spawn() else {
        return;
    };
    let mut input = xclip.stdin.take().unwrap();
    input.write_all(b"<b>a plan</b>").unwrap();
    drop(input);
    assert!(xclip.wait().unwrap().success());
    sealed::wait_for("it is still told that it was shared", || {
        !home.murmur(&["copy", "--notify"]).0
    });
    let notice = home.notices();
    assert!(
        notice.contains("holds something murmur cannot send"),
        "{notice}"
    );
}

#[test]
fn i3_says_if_it_uses_the_keys() {
    let mut home = Home::new();
    let Some(_screen) = home.screen(1600) else {
        return;
    };
    let config = home.path(".config/i3/config");
    fs::write(&config, "font pango:monospace 8\n").unwrap();
    let Some(_i3) = home.i3() else {
        return;
    };
    // Where i3 cannot be told to reload.
    let mut install = home.seal(PROGRAM, &["hotkeys", "install"]);
    assert!(
        install
            .env_remove("DISPLAY")
            .env_remove("XDG_RUNTIME_DIR")
            .output()
            .unwrap()
            .status
            .success()
    );
    let shown = home.ok(&["hotkeys"]);
    assert!(shown.contains("i3 has not loaded these keys"), "{shown}");
    let test = home.test("1").wait_with_output().unwrap();
    let said = String::from_utf8(test.stdout).unwrap();
    assert!(said.contains("1. i3 has not loaded the keys"), "{said}");
    let (_, said) = home.murmur(&["doctor"]);
    assert!(
        said.contains("i3 has not loaded the keys of murmur"),
        "{said}"
    );

    assert!(home.i3_msg(&["reload"]).0);
    let shown = home.ok(&["hotkeys"]);
    assert!(!shown.contains("not loaded"), "{shown}");
    let (_, said) = home.murmur(&["doctor"]);
    assert!(said.contains("Ctrl+Alt+Super+C copies"), "{said}");

    // A real key goes the whole way.
    let test = home.test("10");
    let press = home.seal("xdotool", &["key", "ctrl+alt+super+v"]).status();
    if !press.is_ok_and(|status| status.success()) {
        eprintln!("xdotool is missing, so no key was pressed");
        drop(Running(test));
        return;
    }
    let output = test.wait_with_output().unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(said.contains("received Ctrl+Alt+Super+V"), "{said}");
}
