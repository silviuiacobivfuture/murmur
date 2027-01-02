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

const COMMANDS: [(&str, &str); 4] = [
    ("send_clipboard", "copy"),
    ("add_files", "copy --add"),
    ("history", "paste"),
    ("window", "ui --toggle"),
];

/// All that the older version wrote for these settings. Less would be a change of the Human.
fn written(settings: &str) -> String {
    let stored: Value = serde_json::from_str(settings).unwrap();
    let keys = &stored["hotkeys"];
    let mut all: Vec<_> = COMMANDS
        .iter()
        .filter_map(|(name, command)| Some((keys[name].as_str()?.to_owned(), *command)))
        .collect();
    for pair in keys["also"].as_array().into_iter().flatten() {
        let found = COMMANDS.iter().find(|(name, _)| pair[0] == *name);
        all.push((pair[1].as_str().unwrap().into(), found.unwrap().1));
    }
    let mut text = "# Written by murmur, which replaces changes made here.\n".to_owned();
    for (combo, command) in all {
        let (modifiers, key) = combo.rsplit_once('+').unwrap();
        let names = [
            ("Ctrl", "Ctrl"),
            ("Alt", "Mod1"),
            ("Shift", "Shift"),
            ("Super", "Mod4"),
        ];
        let names = names
            .iter()
            .filter(|(name, _)| modifiers.split('+').any(|it| it == *name));
        let names: Vec<_> = names.map(|(_, name)| *name).collect();
        text += &format!(
            "bindsym {}+{} exec --no-startup-id /old/murmur {command} --notify\n",
            names.join("+"),
            key.to_lowercase()
        );
    }
    text
}

/// A home as an older version left it, with i3.
fn updated(settings: &str, config: &str) -> Home {
    let home = Home::new();
    fs::write(home.path(".config/i3/config"), config).unwrap();
    fs::create_dir(home.path(".config/i3/config.d")).unwrap();
    fs::write(
        home.path(".config/i3/config.d/murmur.conf"),
        written(settings),
    )
    .unwrap();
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

/// The same with both sets, as 0.8 left it.
fn both() -> String {
    let also = r#""also": [["history", "Ctrl+Alt+Shift+V"], ["window", "Ctrl+Alt+Shift+M"]],"#;
    SETTINGS.replace("\"hotkeys\": {", &format!("\"hotkeys\": {{ {also}"))
}

fn told(said: &str) -> Option<&str> {
    said.lines().find(|line| line.starts_with('{'))
}

#[test]
fn the_keys_of_older_versions_become_the_usual_ones() {
    let usual = SETTINGS.replace("Alt+Shift+Super", "Ctrl+Alt+Shift");
    for old in [SETTINGS, OLDEST, &both(), &usual] {
        let home = updated(old, CONFIG);
        let said = home.ok(&["hotkeys", "refresh", "--json"]);
        let news = "murmur has new keys: Ctrl+Alt+Super+C copies (before: ";
        assert!(said.contains(news), "{said}");
        let file = keys(&home);
        for (letter, command) in [
            ("c", "copy"),
            ("equal", "copy --add"),
            ("v", "paste"),
            ("m", "ui --toggle"),
        ] {
            let line = format!(
                "bindsym Ctrl+Mod1+Mod4+{letter} exec --no-startup-id {PROGRAM} {command} --notify\n"
            );
            assert!(file.contains(&line), "{line} in {file}");
        }
        assert!(!file.contains("Shift"), "{file}");
        // Older versions read these, in this place and form.
        let stored = settings(&home);
        assert_eq!(stored["hotkeys"]["history"], "Ctrl+Alt+Super+V");
        assert!(stored["hotkeys"]["also"].is_null());
        let before: Value = serde_json::from_str(old).unwrap();
        assert_eq!(stored["cursor"], before["cursor"]);
        let shown = home.ok(&["hotkeys"]);
        assert!(shown.contains("The old ones are gone"), "{shown}");
        assert!(!shown.contains("has its own keys"), "{shown}");

        // Again, as the service and the update can both do it.
        let again = home.ok(&["hotkeys", "refresh", "--json"]);
        assert!(told(&said).is_some());
        assert_eq!(told(&again), told(&said));
        assert_eq!(keys(&home), file);
    }
}

#[test]
fn keys_that_the_human_chose_stay_as_they_are() {
    // One key differs, so this is a choice of the Human.
    let home = updated(&SETTINGS.replace("Super+M", "Super+N"), CONFIG);
    home.ok(&["hotkeys", "refresh"]);
    assert!(!keys(&home).contains("Ctrl+"), "{}", keys(&home));
    // So are the old ones, if somebody sets them with this version.
    let home = updated(SETTINGS, CONFIG);
    home.ok(&["hotkeys", "refresh"]);
    let mut install = vec!["hotkeys", "install"];
    install.extend([
        "--copy",
        "Ctrl+Alt+Shift+C",
        "--add",
        "Ctrl+Alt+Shift+Equal",
    ]);
    install.extend([
        "--paste",
        "Ctrl+Alt+Shift+V",
        "--window",
        "Ctrl+Alt+Shift+M",
    ]);
    home.ok(&install);
    let file = keys(&home);
    home.ok(&["hotkeys", "refresh"]);
    assert_eq!(keys(&home), file);
    assert!(file.contains("Ctrl+Mod1+Shift+v "), "{file}");
    let shown = home.ok(&["hotkeys"]);
    assert!(!shown.contains("The old ones are gone"), "{shown}");
}

/// Never a part of both sets.
#[test]
fn all_old_keys_stay_if_one_of_the_new_ones_is_taken() {
    let config = format!("{CONFIG}bindsym Ctrl+Mod1+Mod4+v exec mine\n");
    let home = updated(SETTINGS, &config);
    let said = home.ok(&["hotkeys", "refresh", "--json"]);
    assert!(
        said.contains("Ctrl+Alt+Super+V is already used by") && said.contains("mine"),
        "{said}"
    );
    let file = keys(&home);
    assert_eq!(
        file.matches("bindsym Mod1+Shift+Mod4+").count(),
        4,
        "{file}"
    );
    assert!(!file.contains("Ctrl+"), "{file}");
    assert!(home.ok(&["hotkeys"]).contains("stay as they were here"));
}

#[test]
fn old_keys_that_were_never_set_up_do_not_come_back() {
    let home = updated(SETTINGS, CONFIG);
    fs::remove_file(home.path(".config/i3/config.d/murmur.conf")).unwrap();
    home.ok(&["hotkeys", "refresh"]);
    let said = home.ok(&["hotkeys", "install"]);
    assert!(said.contains("Ctrl+Alt+Super+V"), "{said}");
    assert!(!keys(&home).contains("Shift"), "{}", keys(&home));
}

#[test]
fn what_fails_is_told_by_doctor() {
    let home = updated(
        &SETTINGS.replace("Super+C", "Super+N"),
        &format!("{CONFIG}bindsym Mod1+Shift+Mod4+n exec mine\n"),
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
    assert!(!loaded(&home).contains("Ctrl+Mod1+Mod4+v"));
    let mut refresh = home.seal(PROGRAM, &["hotkeys", "refresh"]);
    assert!(
        refresh
            .env_remove("DISPLAY")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(loaded(&home).contains("Ctrl+Mod1+Mod4+v"));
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
        keys(&home).contains("Ctrl+Mod1+Mod4+v")
    });
    let mut notices = String::new();
    wait_for("nothing was said", || {
        notices += &home.notices();
        notices.contains("murmur has new keys")
    });
}

#[test]
fn cosmic_and_a_portal_get_the_new_keys() {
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
    let lines = COMMANDS.iter().zip(["c", "equal", "v", "m"]).map(|((_, command), key)| {
        format!(
            r#"(modifiers: [Alt, Shift, Super], key: "{key}"): Spawn("/old/murmur {command} --notify"), "#
        )
    });
    let old = format!("{{ {} }}", lines.collect::<String>());
    fs::write(folder.join("custom"), old).unwrap();
    run("COSMIC", &["hotkeys", "refresh"]);
    let text = fs::read_to_string(folder.join("custom")).unwrap();
    assert!(text.contains(r#"[Ctrl, Alt, Super], key: "v""#), "{text}");
    assert_eq!(text.matches("Spawn(").count(), 4, "{text}");

    let listens = SETTINGS.replace("false", "true");
    fs::write(home.path("data/murmur/settings.json"), listens).unwrap();
    // What is done is in there, so this is a machine that has the old keys still.
    for file in ["moving-on.json", "hotkeys-update.json"] {
        fs::remove_file(home.path("data/murmur").join(file)).unwrap();
    }
    let said = run("KDE", &["hotkeys", "refresh"]);
    // The desktop asks the Human, and can keep what it had.
    let shown = run("KDE", &["hotkeys"]);
    assert!(
        shown.contains("Your desktop may ask you, or keep the old ones."),
        "{said}\n{shown}"
    );
}

#[test]
fn murmur_waits_for_the_new_keys_where_the_desktop_does_not() {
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
    home.ok(&["hotkeys", "refresh"]);
    // It notices the change by itself.
    wait_for("the new keys are not used", || state.exists());
    for (keys, works) in [("ctrl+alt+super+v", true), ("alt+shift+super+v", false)] {
        let test = home.test("5");
        let press = home.seal("xdotool", &["key", keys]).status();
        let pressed = press.is_ok_and(|status| status.success());
        let said = test.wait_with_output().unwrap().stdout;
        let said = String::from_utf8(said).unwrap();
        assert!(
            !pressed || said.contains("murmur received") == works,
            "{keys}: {said}"
        );
    }
}
