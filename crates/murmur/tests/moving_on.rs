//! What a machine does by itself after an update from 0.7.1, 0.8.0 or 0.8.1: once, twice, cut in
//! the middle, and after a rollback. The homes are as those versions leave them.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod sealed;

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use sealed::{Home, PROGRAM, Running, wait_for};
use serde_json::{Value, json};

const KEYS: &str = ".config/i3/config.d/murmur.conf";
const RECORD: &str = "data/murmur/moving-on.json";

/// The file of 0.8, with the keys that it set up by itself.
fn old_keys() -> String {
    let mut text = "# Written by murmur, which replaces changes made here.\n\
                    # To remove it, run `murmur hotkeys remove`.\n"
        .to_owned();
    for (key, command) in [
        ("c", "copy"),
        ("equal", "copy --add"),
        ("v", "paste"),
        ("m", "ui --toggle"),
    ] {
        text += &format!(
            "bindsym Mod1+Shift+Mod4+{key} exec --no-startup-id /old/murmur {command} --notify\n"
        );
    }
    text
}

fn script(home: &Home, name: &str, text: &str) {
    let file = home.path("bin").join(name);
    fs::write(&file, format!("#!/bin/sh\n{text}\n")).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
}

/// With i3, old keys and an old plugin. Claude Code is a script that notes what it was told.
fn old_home() -> Home {
    let home = Home::new();
    fs::write(
        home.path(".config/i3/config"),
        "include config.d/*.conf\nbindsym Mod4+s exec mine\n",
    )
    .unwrap();
    fs::create_dir(home.path(".config/i3/config.d")).unwrap();
    fs::write(home.path(KEYS), old_keys()).unwrap();
    let plugin = home.path("data/murmur/plugin/murmur/.claude-plugin");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(plugin.join("plugin.json"), r#"{"version":"0.8.1"}"#).unwrap();
    let keys = |key: &str| format!("Alt+Shift+Super+{key}");
    let settings = json!({ "cursor": "off", "listen": false, "hotkeys": {
        "send_clipboard": keys("C"), "add_files": keys("Equal"),
        "history": keys("V"), "window": keys("M"),
    }});
    fs::write(home.path("data/murmur/settings.json"), settings.to_string()).unwrap();
    let told = r#"{"version":"0.8.1","change":null,"failure":null}"#;
    fs::write(home.path("data/murmur/hotkeys-update.json"), told).unwrap();
    script(&home, "claude", "echo \"$@\" >> \"$HOME/claude-told\"");
    home
}

fn moves(home: &Home) -> Value {
    let said = home.ok(&["moving-on", "--json"]);
    serde_json::from_str(said.lines().last().unwrap()).unwrap()
}

fn step<'a>(moved: &'a Value, name: &str) -> &'a Value {
    let mut steps = moved["steps"].as_array().unwrap().iter();
    let found = steps.find(|step| step["step"] == name);
    found.unwrap_or_else(|| panic!("no {name} in {moved}"))
}

fn read(home: &Home, name: &str) -> String {
    fs::read_to_string(home.path(name)).unwrap_or_default()
}

#[test]
fn all_parts_become_new_and_a_second_time_changes_nothing() {
    let home = old_home();
    let moved = moves(&home);
    assert_eq!(moved["before"], "0.8.1");
    let said = step(&moved, "keys")["said"].as_str().unwrap().to_owned();
    for part in ["Ctrl+Alt+Super+V pastes", "(before: Super+Alt+Shift+V)"] {
        let other = part.replace("Super+Alt+Shift", "Alt+Shift+Super");
        assert!(said.contains(part) || said.contains(&other), "{said}");
    }
    assert_eq!(step(&moved, "plugin")["state"], "done");
    let keys = read(&home, KEYS);
    assert!(keys.contains("Ctrl+Mod1+Mod4+v") && !keys.contains("Shift"));
    let told = read(&home, "claude-told");
    assert!(told.contains("plugin update"), "{told}");

    assert_eq!(moves(&home), moved);
    assert_eq!(read(&home, KEYS), keys);
    assert_eq!(
        read(&home, "claude-told"),
        told,
        "the plugin was new already"
    );
}

/// As if the computer stopped while the file with the keys was being written.
#[test]
fn a_cut_in_the_middle_is_no_change_of_the_human() {
    let home = old_home();
    let half: Vec<_> = old_keys().lines().take(3).map(str::to_owned).collect();
    fs::write(home.path(KEYS), half.join("\n")).unwrap();
    moves(&home);
    assert_eq!(read(&home, KEYS), half.join("\n"), "somebody took keys out");

    let mut record: Value = serde_json::from_str(&read(&home, RECORD)).unwrap();
    record["keys_begun"] = true.into();
    record["keys_settled"] = false.into();
    record["steps"] = json!([]);
    fs::write(home.path(RECORD), record.to_string()).unwrap();
    fs::remove_file(home.path("data/murmur/hotkeys-update.json")).unwrap();
    let moved = moves(&home);
    assert_eq!(step(&moved, "keys")["state"], "done");
    assert!(read(&home, KEYS).contains("Ctrl+Mod1+Mod4+v"));
    // A record that is damaged only means that all is looked at again.
    fs::write(home.path(RECORD), "{").unwrap();
    assert_eq!(step(&moves(&home), "plugin")["state"], "done");
}

#[test]
fn what_the_human_changed_stays_and_is_named() {
    let home = old_home();
    let own = old_keys() + "bindsym Mod4+x exec mine\n";
    fs::write(home.path(KEYS), &own).unwrap();
    let moved = moves(&home);
    let keys = step(&moved, "keys");
    assert_eq!(keys["state"], "kept");
    assert!(keys["why"].as_str().unwrap().contains("murmur.conf"));
    assert!(
        keys["fix"]
            .as_str()
            .unwrap()
            .contains("murmur hotkeys install --copy")
    );
    moves(&home);
    assert_eq!(read(&home, KEYS), own);
    assert!(read(&home, "data/murmur/settings.json").contains("Shift"));
    assert!(home.ok(&["hotkeys"]).contains("Your keys stay as they are"));
}

/// 0.8 takes away what this version notes about a choice in its own file.
#[test]
fn old_keys_that_were_chosen_stay_after_a_rollback_and_another_update() {
    let home = old_home();
    moves(&home);
    let chosen = "hotkeys install --copy Ctrl+Alt+Shift+C --add Ctrl+Alt+Shift+Equal \
                  --paste Ctrl+Alt+Shift+V --window Ctrl+Alt+Shift+M";
    home.ok(&chosen.split_whitespace().collect::<Vec<_>>());
    let keys = read(&home, KEYS);
    fs::write(
        home.path("data/murmur/hotkeys-update.json"),
        r#"{"version":"0.8.1","change":null,"failure":null}"#,
    )
    .unwrap();
    let plugin = home.path("data/murmur/plugin/murmur/.claude-plugin/plugin.json");
    fs::write(&plugin, r#"{"version":"0.8.1"}"#).unwrap();
    // The same version, put there at another time.
    let mut record: Value = serde_json::from_str(&read(&home, RECORD)).unwrap();
    record["installed"] = 1.into();
    fs::write(home.path(RECORD), record.to_string()).unwrap();
    let moved = moves(&home);
    assert_eq!(moved["before"], "0.8.1");
    assert_eq!(read(&home, KEYS), keys);
    assert!(!fs::read_to_string(plugin).unwrap().contains("0.8.1"));
}

#[test]
fn a_plugin_that_fails_is_tried_again() {
    let home = old_home();
    script(&home, "claude", "echo no room >&2; exit 1");
    let (worked, said) = home.murmur(&["moving-on", "--json"]);
    assert!(!worked);
    let moved: Value = said
        .lines()
        .find_map(|it| serde_json::from_str(it).ok())
        .unwrap();
    assert_eq!(step(&moved, "plugin")["state"], "failed");
    assert_eq!(step(&moved, "keys")["state"], "done", "the others go on");
    script(&home, "claude", "exit 0");
    assert_eq!(step(&moves(&home), "plugin")["state"], "done");
}

/// The released programs of before, with a colon between them: the real ones leave what the
/// tests above only describe.
fn released() -> Vec<PathBuf> {
    let all = std::env::var("MURMUR_RELEASED").unwrap_or_default();
    let all: Vec<_> = all
        .split(':')
        .filter(|it| !it.is_empty())
        .map(PathBuf::from)
        .collect();
    if all.is_empty() {
        eprintln!("MURMUR_RELEASED names no older program, so this was not tested");
    }
    all
}

/// The program at the place where an update puts the next one.
fn installed(home: &Home, program: &std::path::Path) -> PathBuf {
    let place = home.path(".local/bin/murmur");
    fs::create_dir_all(place.parent().unwrap()).unwrap();
    let next = place.with_extension("next");
    fs::copy(program, &next).unwrap();
    fs::set_permissions(&next, fs::Permissions::from_mode(0o755)).unwrap();
    fs::rename(next, &place).unwrap();
    place
}

#[test]
fn homes_of_released_versions_become_new() {
    for old in released() {
        let home = old_home();
        fs::remove_dir_all(home.path("data")).unwrap();
        fs::remove_file(home.path(KEYS)).unwrap();
        let program = installed(&home, &old);
        for arguments in [&["hotkeys", "install"][..], &["plugin", "install"]] {
            let output = home.seal(&program, arguments).output().unwrap();
            assert!(output.status.success(), "{old:?}: {output:?}");
        }
        let before = read(&home, KEYS);
        installed(&home, PROGRAM.as_ref());
        let run = || {
            let output = home
                .seal(&program, &["moving-on", "--json"])
                .output()
                .unwrap();
            assert!(output.status.success(), "{old:?}: {output:?}");
            let said = String::from_utf8(output.stdout).unwrap();
            serde_json::from_str::<Value>(said.lines().last().unwrap()).unwrap()
        };
        let moved = run();
        assert_eq!(step(&moved, "keys")["state"], "done", "{before}");
        assert_eq!(step(&moved, "plugin")["state"], "done");
        let keys = read(&home, KEYS);
        assert!(
            keys.contains("Ctrl+Mod1+Mod4+v") && !keys.contains("Shift"),
            "{keys}"
        );
        assert_eq!(run(), moved);

        // Back to the old one, which works with what it finds, and here again.
        installed(&home, &old);
        for arguments in [&["hotkeys", "refresh"][..], &["plugin", "install"]] {
            assert!(home.seal(&program, arguments).status().unwrap().success());
        }
        installed(&home, PROGRAM.as_ref());
        assert_eq!(step(&run(), "plugin")["state"], "done");
        assert_eq!(read(&home, KEYS), keys);
    }
}

/// i3 started it, so nothing else would end it before the next login.
#[test]
fn an_old_desktop_part_makes_room_for_one_new_one() {
    for (number, old) in released().into_iter().enumerate() {
        let mut home = old_home();
        let Some(_screen) = home.screen(3100 + 7 * u32::try_from(number).unwrap()) else {
            return;
        };
        let program = installed(&home, &old);
        let mut started = Running(home.seal(&program, &["desktop"]).spawn().unwrap());
        let lock = home.path("run/desktop.lock");
        wait_for("the old one did not start", || lock.exists());
        installed(&home, PROGRAM.as_ref());
        // Without a display of its own, as a service that starts before the desktop.
        let _daemon = {
            script(&home, "tailscale", "echo '{\"BackendState\":\"Stopped\"}'");
            let mut daemon = home.seal(&program, &["daemon", "--port", "47999"]);
            Running(daemon.env_remove("DISPLAY").spawn().unwrap())
        };
        wait_for("the old one goes on", || {
            started.0.try_wait().unwrap().is_some()
        });
        let version = env!("CARGO_PKG_VERSION");
        let named = || fs::read_to_string(&lock).unwrap_or_default();
        wait_for("no new one came", || named().ends_with(version));
        let pid = named().split(' ').next().unwrap().to_owned();
        let environ = fs::read(format!("/proc/{pid}/environ")).unwrap();
        let display = format!("DISPLAY={}", home.display.as_ref().unwrap());
        let environ = String::from_utf8_lossy(&environ).into_owned();
        assert!(
            environ.contains(&display),
            "it knows the desktop of the old one"
        );
        // A second one finds the place taken.
        let second = home.seal(&program, &["desktop"]).status().unwrap();
        assert_eq!(second.code(), Some(5));
    }
}
