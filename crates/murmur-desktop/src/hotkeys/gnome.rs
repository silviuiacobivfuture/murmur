//! Custom shortcuts in GNOME's settings, through its own `gsettings` command.
//! They are visible under Settings, Keyboard, and work on X11 and Wayland.

use std::{path::Path, process::Command};

use super::{Action, Hotkeys};
use crate::DesktopError;

const KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const FOLDER: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";
const LIST: &str = "custom-keybindings";
/// Where GNOME keeps its other shortcuts.
const OTHERS: [&str; 4] = [
    "org.gnome.desktop.wm.keybindings",
    "org.gnome.shell.keybindings",
    "org.gnome.mutter.keybindings",
    KEYS,
];

/// Runs `gsettings` with arguments and returns what it printed.
pub type Run<'a> = &'a dyn Fn(&[&str]) -> Result<String, DesktopError>;

/// The real one.
pub fn gsettings(arguments: &[&str]) -> Result<String, DesktopError> {
    let failed = |why: String| DesktopError::Hotkeys(format!("gsettings: {why}"));
    let output = Command::new("gsettings").args(arguments).output();
    let output = output.map_err(|error| failed(error.to_string()))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let why = String::from_utf8_lossy(&output.stderr);
    Err(failed(crate::text::one_line(&why, 200)))
}

fn path(action: Action) -> String {
    format!("{FOLDER}{}/", action.id())
}

fn schema(action: Action) -> String {
    format!("{KEYS}.custom-keybinding:{}", path(action))
}

/// Text in the form that gsettings reads.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// The paths in a list such as `['/a/', '/b/']` or `@as []`.
fn listed(run: Run<'_>) -> Result<Vec<String>, DesktopError> {
    let list = run(&["get", KEYS, LIST])?;
    let paths = list.split('\'').skip(1).step_by(2);
    Ok(paths.map(str::to_owned).collect())
}

fn set_list(run: Run<'_>, paths: &[String]) -> Result<(), DesktopError> {
    let paths: Vec<_> = paths.iter().map(|path| quoted(path)).collect();
    let list = format!("[{}]", paths.join(", "));
    run(&["set", KEYS, LIST, &list]).map(|_| ())
}

pub fn are_installed(run: Run<'_>) -> bool {
    let ours = path(Action::SendClipboard);
    listed(run).is_ok_and(|paths| paths.contains(&ours))
}

/// Something of GNOME's that already uses one of the combinations.
pub fn conflict(run: Run<'_>, hotkeys: &Hotkeys) -> Option<DesktopError> {
    let taken = |combo: &super::Combo, line: &str| {
        let wanted = combo.for_gnome().to_lowercase();
        let used = line.split('\'').skip(1).step_by(2);
        // The order of modifiers may differ.
        used.map(sorted).any(|used| used == sorted(&wanted))
    };
    let mut lines = String::new();
    for schema in OTHERS {
        // Not every version has all of them.
        lines += &run(&["list-recursively", schema]).unwrap_or_default();
    }
    for other in listed(run).unwrap_or_default() {
        if !Action::ALL.iter().any(|action| path(*action) == other) {
            let schema = format!("{KEYS}.custom-keybinding:{other}");
            let binding = run(&["get", &schema, "binding"]).unwrap_or_default();
            let name = run(&["get", &schema, "name"]).unwrap_or_default();
            let name = name.trim().trim_matches('\'');
            lines += &format!("custom {name} {binding}\n");
        }
    }
    Action::ALL.into_iter().find_map(|action| {
        let combo = hotkeys.get(action);
        let line = lines.lines().find(|line| taken(combo, line))?;
        let mut words = line.split(' ').skip(1);
        let by = match line.starts_with("custom ") {
            true => line.split('\'').next().unwrap_or_default().trim(),
            false => words.next().unwrap_or_default(),
        };
        Some(DesktopError::HotkeyTaken {
            combo: combo.to_string(),
            by: format!("GNOME ({by})"),
        })
    })
}

/// `<shift><control>c` and `<Control><Shift>c` mean the same.
fn sorted(accelerator: &str) -> Vec<String> {
    let lower = accelerator.to_lowercase().replace("<primary>", "<control>");
    let mut parts: Vec<_> = lower.split_inclusive('>').map(str::to_owned).collect();
    parts.sort();
    parts
}

/// Sets them all. Other shortcuts stay as they are.
pub fn install(run: Run<'_>, hotkeys: &Hotkeys, program: &Path) -> Result<(), DesktopError> {
    hotkeys.validate()?;
    if let Some(conflict) = conflict(run, hotkeys) {
        return Err(conflict);
    }
    let mut paths = listed(run)?;
    for action in Action::ALL {
        let schema = schema(action);
        // GNOME splits it into words as a shell does.
        let command = format!(
            "{} {}",
            quoted_for_shell(&program.to_string_lossy()),
            action.arguments()
        );
        let binding = hotkeys.get(action).for_gnome();
        for (key, value) in [
            ("name", action.title()),
            ("command", &command),
            ("binding", &binding),
        ] {
            run(&["set", &schema, key, &quoted(value)])?;
        }
        if !paths.contains(&path(action)) {
            paths.push(path(action));
        }
    }
    // Last, so that no half-written one is ever active.
    set_list(run, &paths)
}

fn quoted_for_shell(word: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._-".contains(c);
    if word.chars().all(is_plain) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// Takes out murmur's own. Returns whether there were any.
pub fn remove(run: Run<'_>) -> Result<bool, DesktopError> {
    let ours: Vec<_> = Action::ALL.iter().map(|action| path(*action)).collect();
    let mut paths = listed(run)?;
    let before = paths.len();
    paths.retain(|path| !ours.contains(path));
    if paths.len() == before {
        return Ok(false);
    }
    set_list(run, &paths)?;
    for action in Action::ALL {
        run(&["reset-recursively", &schema(action)])?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, collections::BTreeMap};

    use super::*;

    /// Keeps settings as gsettings prints them.
    #[derive(Default)]
    struct Fake(RefCell<BTreeMap<(String, String), String>>);

    impl Fake {
        fn run(&self, arguments: &[&str]) -> Result<String, DesktopError> {
            let mut settings = self.0.borrow_mut();
            match arguments {
                ["get", schema, key] => {
                    let found = settings.get(&((*schema).into(), (*key).into()));
                    Ok(found.cloned().unwrap_or_else(|| "@as []\n".into()))
                }
                ["set", schema, key, value] => {
                    settings.insert(((*schema).into(), (*key).into()), format!("{value}\n"));
                    Ok(String::new())
                }
                ["reset-recursively", schema] => {
                    settings.retain(|(known, _), _| known != schema);
                    Ok(String::new())
                }
                ["list-recursively", schema] => {
                    let of = settings.iter().filter(|((known, _), _)| known == schema);
                    Ok(of.map(|((s, k), v)| format!("{s} {k} {v}")).collect())
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    #[test]
    fn ours_are_added_and_taken_out_and_others_stay() {
        let fake = Fake::default();
        let run = |arguments: &[&str]| fake.run(arguments);
        let other = format!("['{FOLDER}custom0/']");
        run(&["set", KEYS, LIST, &other]).unwrap();
        let theirs = format!("{KEYS}.custom-keybinding:{FOLDER}custom0/");
        run(&["set", &theirs, "binding", "'<Super>t'"]).unwrap();
        run(&["set", &theirs, "name", "'My terminal'"]).unwrap();
        let before = fake.0.borrow().clone();
        assert!(!are_installed(&run) && !remove(&run).unwrap());

        let program = Path::new("/home/an o'neil/murmur");
        for _ in 0..2 {
            install(&run, &Hotkeys::default(), program).unwrap();
        }
        assert!(are_installed(&run));
        assert_eq!(listed(&run).unwrap().len(), 5);
        let command = run(&["get", &schema(Action::AddFiles), "command"]).unwrap();
        assert_eq!(
            command,
            r"'\'/home/an o\'\\\'\'neil/murmur\' copy --add --notify'".to_owned() + "\n"
        );
        let binding = run(&["get", &schema(Action::Window), "binding"]).unwrap();
        assert_eq!(binding, "'<Control><Alt><Shift>m'\n");
        assert!(remove(&run).unwrap());
        assert_eq!(*fake.0.borrow(), {
            let mut expected = before;
            let list = (KEYS.to_owned(), LIST.to_owned());
            expected.insert(list, format!("{other}\n"));
            expected
        });
    }

    #[test]
    fn a_combination_that_is_taken_is_not_used() {
        let fake = Fake::default();
        let run = |arguments: &[&str]| fake.run(arguments);
        let wm = OTHERS[0];
        run(&[
            "set",
            wm,
            "minimize",
            "['<Super>h', '<Shift><Primary><Alt>v']",
        ])
        .unwrap();
        let error = install(&run, &Hotkeys::default(), Path::new("/bin/murmur")).unwrap_err();
        let DesktopError::HotkeyTaken { combo, by } = error else {
            panic!("{error:?}");
        };
        assert_eq!(
            (combo.as_str(), by.as_str()),
            ("Ctrl+Alt+Shift+V", "GNOME (minimize)")
        );
        assert!(!are_installed(&run));
    }
}
