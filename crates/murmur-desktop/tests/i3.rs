#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{fs, path::PathBuf};

use murmur_desktop::{
    DesktopError,
    hotkeys::{Action, Hotkeys},
    i3::{self, Commands, Folders, Setup},
};

struct Home {
    _folder: tempfile::TempDir,
    folders: Folders,
}

impl Home {
    fn new(config: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().canonicalize().unwrap();
        let folders = Folders {
            config: home.join(".config"),
            home,
        };
        fs::create_dir_all(folders.config.join("i3")).unwrap();
        let home = Self {
            _folder: folder,
            folders,
        };
        fs::write(home.config(), config).unwrap();
        home
    }

    fn config(&self) -> PathBuf {
        self.folders.config.join("i3/config")
    }

    fn file(&self) -> PathBuf {
        self.folders.config.join("i3/config.d/murmur.conf")
    }

    fn add(&self, name: &str, text: &str) {
        let path = self.folders.config.join("i3").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn plan(&self, setup: &Setup) -> i3::Plan {
        i3::plan(&self.config(), &self.folders, setup).unwrap()
    }

    /// Every file and its contents, except backups.
    fn snapshot(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let pattern = format!("{}/i3/**/*", self.folders.config.display());
        glob::glob(&pattern)
            .unwrap()
            .flatten()
            .filter(|path| !path.to_string_lossy().contains("murmur-backup"))
            .map(|path| (path.clone(), fs::read(&path).unwrap_or_default()))
            .collect()
    }
}

fn setup() -> Setup {
    Setup {
        hotkeys: Hotkeys::default(),
        commands: Commands {
            send_clipboard: "copy".into(),
            history: "window --view clipboard".into(),
            window: "window".into(),
        },
        program: "/usr/bin/murmur".into(),
        autostart: Some("service start".into()),
    }
}

/// What the real i3 says about a config. Empty if it is fine, `None` if i3 is
/// not installed. Checking needs no display.
fn i3_complaints(home: &Home) -> Option<String> {
    let output = std::process::Command::new("i3")
        .args(["-C", "-c"])
        .arg(home.config())
        .env_remove("DISPLAY")
        .env("HOME", &home.folders.home)
        .env_remove("XDG_CONFIG_HOME")
        .output()
        .ok()?;
    let text = [output.stdout, output.stderr].concat();
    Some(String::from_utf8_lossy(&text).into_owned())
}

fn i3_accepts(home: &Home) {
    match i3_complaints(home) {
        Some(text) => assert!(!text.contains("ERROR"), "{text}"),
        None => eprintln!("i3 is not installed, so it did not check the config"),
    }
}

/// Otherwise its silence would prove nothing.
#[test]
fn i3_reports_mistakes() {
    let complaints = i3_complaints(&Home::new("nonsense here\n"));
    assert!(complaints.is_none_or(|text| text.contains("ERROR")));
}

#[test]
fn installs_and_removes_exactly() {
    for (config, includes) in [
        ("set $mod Mod4\nbindsym $mod+d kill\n", false),
        ("bindsym Mod4+d kill", false),
        ("include config.d/*.conf\n", true),
        ("include ~/.config/i3/config.d/*\n", true),
        ("include config.d/*.i3\n", false),
    ] {
        let home = Home::new(config);
        let before = home.snapshot();
        let plan = home.plan(&setup());
        assert_eq!(plan.include.is_none(), includes, "{config:?}");
        assert_eq!(home.snapshot(), before, "planning changed something");

        let changes = i3::apply(&plan).unwrap();
        assert_eq!(changes.changed.len(), if includes { 1 } else { 2 });
        let text = fs::read_to_string(home.file()).unwrap();
        assert!(
            text.contains(
                "\nbindsym Ctrl+Mod1+Shift+c exec --no-startup-id /usr/bin/murmur copy\n"
            )
        );
        i3_accepts(&home);

        // Again: murmur's own bindings are no conflict and nothing changes.
        let plan = home.plan(&setup());
        assert!(plan.conflicts.is_empty() && plan.include.is_none());
        assert_eq!(i3::apply(&plan).unwrap(), i3::Changes::default());

        i3::remove(&home.config()).unwrap();
        assert_eq!(home.snapshot(), before, "{config:?}");
        assert_eq!(i3::remove(&home.config()).unwrap(), i3::Changes::default());
    }
}

#[test]
fn finds_conflicts_through_variables_includes_and_modes() {
    let home = Home::new(
        "set $mode Mod2\nset $m Control\ninclude config.d/*.conf\n\
         mode \"resize\" {\n  bindsym Shift+Mod1+Ctrl+v mode default\n}\n\
         bar {\n  colors {\n    background #000000\n  }\n  bindsym button1 nop\n}\n\
         # bindsym Ctrl+Mod1+Shift+c commented out\n\
         bindsym --release Mod1+$m+Shift+M \\\n  exec firefox\n",
    );
    // Keycode 54 is C, and the variable comes from the including file.
    home.add("config.d/a.conf", "bindcode shift+$m+mod1+54 exec one\n");
    home.add("config.d/a.txt", "bindsym Ctrl+Mod1+Shift+c exec ignored\n");
    let conflicts = home.plan(&setup()).conflicts;
    let found: Vec<_> = conflicts
        .iter()
        .map(|c| (c.action, c.is_blocking()))
        .collect();
    assert_eq!(
        found,
        [
            (Action::SendClipboard, true),
            (Action::History, false),
            (Action::Window, true),
        ]
    );
    let text = conflicts[0].describe();
    assert!(
        text.contains("exec one") && text.contains("a.conf:1"),
        "{text}"
    );
    assert!(conflicts[1].describe().contains("resize"));
}

#[test]
fn a_taken_combination_stops_everything() {
    let home = Home::new("bindsym Ctrl+Shift+Mod1+m exec firefox\n");
    let before = home.snapshot();
    let error = i3::apply(&home.plan(&setup())).unwrap_err();
    assert!(matches!(error, DesktopError::HotkeyTaken { .. }));
    assert_eq!(home.snapshot(), before);

    let mut setup = setup();
    setup
        .hotkeys
        .set(Action::Window, "Super+F9".parse().unwrap());
    i3::apply(&home.plan(&setup)).unwrap();
    i3_accepts(&home);
}

#[test]
fn never_replaces_a_file_it_did_not_write() {
    let home = Home::new("include config.d/*\n");
    home.add("config.d/murmur.conf", "bindsym Mod4+m exec mine\n");
    let before = home.snapshot();
    let refused = |result| matches!(result, Err(DesktopError::NotOurs(_)));
    assert!(refused(i3::apply(&home.plan(&setup()))));
    assert!(refused(i3::remove(&home.config())));
    assert_eq!(home.snapshot(), before);
}

#[test]
fn changes_are_backed_up_where_i3_does_not_read_them() {
    let home = Home::new("include config.d/*\n");
    i3::apply(&home.plan(&setup())).unwrap();
    let old = fs::read(home.file()).unwrap();
    let mut changed = setup();
    changed
        .hotkeys
        .set(Action::Window, "Super+F9".parse().unwrap());
    let changes = i3::apply(&home.plan(&changed)).unwrap();
    assert_eq!(fs::read(&changes.backups[0]).unwrap(), old);
    assert_eq!(changes.backups[0].parent(), home.config().parent());
    i3_accepts(&home);
}

#[cfg(unix)]
#[test]
fn a_linked_config_stays_a_link() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let home = Home::new("");
    let real = home.folders.home.join("dotfiles-config");
    fs::write(&real, "bindsym Mod4+d kill\n").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
    fs::remove_file(home.config()).unwrap();
    symlink(&real, home.config()).unwrap();
    i3::apply(&home.plan(&setup())).unwrap();
    assert!(home.config().is_symlink());
    let text = fs::read_to_string(&real).unwrap();
    assert!(text.contains("include config.d/murmur.conf"));
    let mode = fs::metadata(&real).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
}

#[test]
fn unsafe_commands_are_refused() {
    let home = Home::new("");
    for program in [
        "/opt/a b/murmur",
        "/opt/$(id)/murmur",
        "/a;b",
        "murmur",
        "/a\nexec x",
    ] {
        let setup = Setup {
            program: program.into(),
            ..setup()
        };
        let result = i3::plan(&home.config(), &home.folders, &setup);
        assert!(
            matches!(result, Err(DesktopError::UnsafeCommand(_))),
            "{program:?}"
        );
    }
}

#[test]
fn files_that_include_each_other_are_read_once() {
    let home = Home::new("include a.conf\n");
    home.add(
        "a.conf",
        "include config\ninclude a.conf\nbindsym Mod1+Ctrl+Shift+c kill\n",
    );
    assert_eq!(home.plan(&setup()).conflicts.len(), 1);
}

/// Reads the config of whoever runs the tests, and only reads it.
#[test]
fn the_real_config_can_be_checked() {
    let Some(folders) = Folders::current() else {
        return;
    };
    let Ok(config) = folders.i3_config() else {
        eprintln!("no i3 config here");
        return;
    };
    let before = fs::read(&config).unwrap();
    let plan = i3::plan(&config, &folders, &setup()).unwrap();
    eprintln!("include line needed: {:?}", plan.include);
    for conflict in &plan.conflicts {
        eprintln!(
            "{} {}: {} (blocking: {})",
            conflict.action,
            conflict.combo,
            conflict.describe(),
            conflict.is_blocking()
        );
    }
    assert_eq!(fs::read(&config).unwrap(), before);
}
