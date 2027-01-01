//! What an update does with the keys that an older version set up.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sealed;

use std::{fs, os::unix::fs::PermissionsExt};

use sealed::{Home, PROGRAM, Running, wait_for};
use serde_json::Value;

/// As 0.2.2, 0.5.0 and 0.6.0 wrote them, after the Human took the keys that
/// setup suggested because of Moonlight.
const SETTINGS: &str = r#"{
  "cursor": "all",
  "hotkeys": {
    "send_clipboard": "Alt+Shift+Super+C",
    "add_files": "Alt+Shift+Super+Equal",
    "history": "Alt+Shift+Super+V",
    "window": "Alt+Shift+Super+M"
  },
  "listen": false
}"#;
/// From before files could be added, and kept since.
const OLDEST: &str = r#"{"cursor":"off","hotkeys":{"send_clipboard":"Alt+Shift+Super+C",
    "history":"Alt+Shift+Super+V","window":"Alt+Shift+Super+M"}}"#;
const CONFIG: &str = "bindsym Mod4+s exec moonlight\ninclude config.d/*.conf\n";

/// A home as an older version left it, with i3.
fn updated(settings: &str, config: &str) -> Home {
    let home = Home::new();
    fs::write(home.path(".config/i3/config"), config).unwrap();
    fs::create_dir(home.path(".config/i3/config.d")).unwrap();
    let old = "# Written by murmur, which replaces changes made here.\n\
               bindsym Mod1+Shift+Mod4+c exec --no-startup-id /old/murmur copy --notify\n";
    fs::write(home.path(".config/i3/config.d/murmur.conf"), old).unwrap();
    fs::create_dir_all(home.path("data/murmur")).unwrap();
    fs::write(home.path("data/murmur/settings.json"), settings).unwrap();
    home
}

fn keys(home: &Home) -> String {
    fs::read_to_string(home.path(".config/i3/config.d/murmur.conf")).unwrap()
}

fn settings(home: &Home) -> Value {
    let json = fs::read(home.path("data/murmur/settings.json")).unwrap();
    serde_json::from_slice(&json).unwrap()
}

#[test]
fn the_usual_keys_work_beside_those_that_setup_suggested() {
    for old in [SETTINGS, OLDEST] {
        let home = updated(old, CONFIG);
        let said = home.ok(&["hotkeys", "refresh", "--json"]);
        assert!(
            said.contains("Ctrl+Alt+Shift+C, Ctrl+Alt+Shift+Equal"),
            "{said}"
        );
        for key in ["Mod1+Shift+Mod4+", "Ctrl+Mod1+Shift+"] {
            for (letter, command) in [
                ("c", "copy"),
                ("equal", "copy --add"),
                ("v", "paste"),
                ("m", "ui --toggle"),
            ] {
                let file = keys(&home);
                let line = format!(
                    "bindsym {key}{letter} exec --no-startup-id {PROGRAM} {command} --notify\n"
                );
                assert!(file.contains(&line), "{line} in {file}");
            }
        }
        // Older versions read these four, in this place and form.
        let stored = settings(&home);
        let before: Value = serde_json::from_str(old).unwrap();
        for name in ["send_clipboard", "history", "window"] {
            assert_eq!(stored["hotkeys"][name], before["hotkeys"][name]);
        }
        assert_eq!(stored["cursor"], before["cursor"]);

        let shown = home.ok(&["hotkeys"]);
        assert!(
            shown.contains("Alt+Shift+Super+C or Ctrl+Alt+Shift+C"),
            "{shown}"
        );
        assert!(shown.contains("Both sets of keys work"), "{shown}");
        assert!(!shown.contains("has its own keys"), "{shown}");
        // Again, as the service and the update can both do it.
        let (file, again) = (keys(&home), home.ok(&["hotkeys", "refresh", "--json"]));
        let told = |said: &str| {
            let mut lines = said.lines().filter(|line| line.starts_with('{'));
            lines.next().map(str::to_owned)
        };
        assert!(told(&said).is_some());
        assert_eq!(told(&again), told(&said));
        assert_eq!(keys(&home), file);

        home.ok(&["hotkeys", "remove"]);
        assert!(!home.path(".config/i3/config.d/murmur.conf").exists());
        assert!(settings(&home)["hotkeys"]["also"].is_null());
    }
}

#[test]
fn a_version_before_this_one_can_come_back_and_go_again() {
    let home = updated(SETTINGS, CONFIG);
    home.ok(&["hotkeys", "refresh"]);
    // It leaves out what it does not know, and writes its own four.
    fs::write(home.path("data/murmur/settings.json"), SETTINGS).unwrap();
    home.ok(&["hotkeys", "refresh"]);
    assert!(keys(&home).contains("bindsym Ctrl+Mod1+Shift+c "));
    assert_eq!(
        settings(&home)["hotkeys"]["also"].as_array().unwrap().len(),
        4
    );
}

#[test]
fn keys_that_the_human_chose_or_uses_stay_as_they_are() {
    // One key differs, so this is a choice of the Human.
    let home = updated(&SETTINGS.replace("Super+M", "Super+N"), CONFIG);
    home.ok(&["hotkeys", "refresh"]);
    assert!(!keys(&home).contains("Ctrl+"), "{}", keys(&home));
    let config = format!("{CONFIG}bindsym Ctrl+Mod1+Shift+v exec mine\n");
    let home = updated(SETTINGS, &config);
    home.ok(&["hotkeys", "refresh"]);
    let file = keys(&home);
    assert!(
        file.contains("Ctrl+Mod1+Shift+c ") && !file.contains("Ctrl+Mod1+Shift+v "),
        "{file}"
    );
    let shown = home.ok(&["hotkeys"]);
    assert!(
        shown.contains("Another program uses Ctrl+Alt+Shift+V"),
        "{shown}"
    );
}

#[test]
fn a_new_installation_with_moonlight_gets_both() {
    let home = Home::new();
    fs::write(home.path(".config/i3/config"), CONFIG).unwrap();
    let said = home.ok(&["hotkeys", "install"]);
    assert!(
        said.contains("Alt+Shift+Super+V or Ctrl+Alt+Shift+V"),
        "{said}"
    );
    assert!(keys(&home).contains("Ctrl+Mod1+Shift+v"));
    // Another choice takes the second set out.
    home.ok(&["hotkeys", "install", "--window", "F9"]);
    assert!(!keys(&home).contains("Ctrl+"), "{}", keys(&home));
}

#[test]
fn what_fails_is_told_by_doctor() {
    let home = updated(
        SETTINGS,
        &format!("{CONFIG}bindsym Mod1+Shift+Mod4+c exec mine\n"),
    );
    let (worked, said) = home.murmur(&["hotkeys", "refresh"]);
    assert!(!worked && said.contains("its hotkeys are not"), "{said}");
    let (_, said) = home.murmur(&["doctor"]);
    assert!(
        said.contains("murmur is updated, but its hotkeys are not"),
        "{said}"
    );
    fs::write(home.path(".config/i3/config"), CONFIG).unwrap();
    home.ok(&["hotkeys", "refresh"]);
    assert!(!home.murmur(&["doctor"]).1.contains("its hotkeys are not"));
}

/// The computer at the other end of a stream gets only the keys that Moonlight leaves, and
/// nothing there tells of Moonlight.
#[test]
fn without_a_trace_of_moonlight_both_sets_work_too() {
    let config = CONFIG.replace("bindsym Mod4+s exec moonlight\n", "");
    let home = updated(
        &SETTINGS.replace("Alt+Shift+Super", "Ctrl+Alt+Shift"),
        &config,
    );
    home.ok(&["hotkeys", "refresh"]);
    for key in ["Mod1+Shift+Mod4+v ", "Ctrl+Mod1+Shift+v "] {
        assert!(keys(&home).contains(key), "{key} in {}", keys(&home));
    }
    assert!(
        home.ok(&["hotkeys"])
            .contains("Capture system keyboard shortcuts")
    );
    // A key that the Human uses stays theirs.
    let config = format!("{config}bindsym Mod1+Shift+Mod4+m exec mine\n");
    fs::write(home.path(".config/i3/config"), config).unwrap();
    home.ok(&["hotkeys", "refresh"]);
    assert!(
        !keys(&home).contains("Mod1+Shift+Mod4+m "),
        "{}",
        keys(&home)
    );
}

/// An update that another machine asked for has no terminal and no display.
#[test]
fn i3_uses_the_new_keys_after_an_update_without_a_display() {
    let mut home = updated(SETTINGS, CONFIG);
    let Some(_screen) = home.screen(2100) else {
        return;
    };
    let Some(_i3) = home.i3() else {
        return;
    };
    let loaded = |home: &Home| home.i3_msg(&["-r", "-t", "get_config"]).1;
    assert!(!loaded(&home).contains("Ctrl+Mod1+Shift+v"));
    let mut refresh = home.seal(PROGRAM, &["hotkeys", "refresh"]);
    assert!(
        refresh
            .env_remove("DISPLAY")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(loaded(&home).contains("Ctrl+Mod1+Shift+v"));
}

/// The version before this one runs the update and says nothing about the keys.
#[test]
fn the_desktop_part_of_a_new_version_does_it_by_itself() {
    let home = updated(SETTINGS, CONFIG);
    // As installed, since a program that was just built leaves the keys alone.
    let program = home.path(".local/bin/murmur");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::copy(PROGRAM, &program).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let desktop = home.seal(&program, &["desktop"]).spawn().unwrap();
    let _desktop = Running(desktop);
    wait_for("the keys were not brought in order", || {
        keys(&home).contains("Ctrl+Mod1+Shift+v")
    });
    let mut notices = String::new();
    wait_for("nothing was said", || {
        notices += &home.notices();
        notices.contains("These keys now work as well")
    });
}

#[test]
fn cosmic_gets_both_and_a_portal_keeps_one() {
    let home = updated(SETTINGS, "");
    let run = |desktop: &str, arguments: &[&str]| {
        let mut command = home.seal(PROGRAM, arguments);
        command.env("WAYLAND_DISPLAY", "w");
        let output = command.env("XDG_CURRENT_DESKTOP", desktop).output();
        let output = output.unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let folder = home.path(".config/cosmic/com.system76.CosmicSettings.Shortcuts/v1");
    fs::create_dir_all(&folder).unwrap();
    let old =
        r#"{ (modifiers: [Alt, Shift, Super], key: "c"): Spawn("/old/murmur copy --notify"), }"#;
    fs::write(folder.join("custom"), old).unwrap();
    run("COSMIC", &["hotkeys", "refresh"]);
    let text = fs::read_to_string(folder.join("custom")).unwrap();
    assert!(text.contains(r#"[Alt, Shift, Super], key: "v""#), "{text}");
    assert!(text.contains(r#"[Ctrl, Alt, Shift], key: "v""#), "{text}");
    assert_eq!(text.matches("Spawn(").count(), 8, "{text}");

    let listens = SETTINGS.replace("false", "true");
    fs::write(home.path("data/murmur/settings.json"), listens).unwrap();
    run("KDE", &["hotkeys", "refresh"]);
    let shown = run("KDE", &["hotkeys"]);
    assert!(shown.contains("holds only one set"), "{shown}");
    assert!(shown.contains("has its own keys"), "{shown}");
}

#[test]
fn murmur_waits_for_both_where_the_desktop_does_not() {
    let mut home = Home::new();
    let Some(_screen) = home.screen(2600) else {
        return;
    };
    fs::create_dir_all(home.path("data/murmur")).unwrap();
    let listens = SETTINGS.replace("false", "true");
    fs::write(home.path("data/murmur/settings.json"), listens).unwrap();
    let _desktop = Running(home.seal(PROGRAM, &["desktop"]).spawn().unwrap());
    let state = home.path("data/murmur/hotkeys.json");
    wait_for("nobody waits for the keys", || state.exists());
    fs::remove_file(&state).unwrap();
    home.ok(&["hotkeys", "refresh"]);
    // It notices the change by itself.
    wait_for("the new keys are not used", || state.exists());
    for keys in ["ctrl+alt+shift+v", "alt+shift+super+v"] {
        let test = home.test("5");
        let press = home.seal("xdotool", &["key", keys]).status();
        let pressed = press.is_ok_and(|status| status.success());
        let said = test.wait_with_output().unwrap().stdout;
        let said = String::from_utf8(said).unwrap();
        assert!(
            !pressed || said.contains("murmur received"),
            "{keys}: {said}"
        );
    }
}
