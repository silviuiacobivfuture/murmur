//! Custom shortcuts in GNOME's settings, through its own `gsettings` command.
//! They are visible under Settings, Keyboard, and work on X11 and Wayland.

use std::{path::Path, process::Command};

use super::{Action, Hotkeys, Sets, edited::differs};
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

/// Older versions had a second set of keys, which goes with the next change.
fn second(action: Action) -> String {
    format!("{FOLDER}{}-2/", action.id())
}

fn ours() -> impl Iterator<Item = String> {
    let own = Action::ALL.into_iter().map(path);
    own.chain(Action::ALL.into_iter().map(second))
}

fn schema(path: &str) -> String {
    format!("{KEYS}.custom-keybinding:{path}")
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

/// Whether the Human changed them in the settings of GNOME, see `hotkeys::edited`.
pub fn is_edited(run: Run<'_>, sets: &Sets) -> Result<bool, DesktopError> {
    let paths = listed(run)?;
    let mut found = Vec::new();
    for action in Action::ALL {
        for path in [path(action), second(action)] {
            if !paths.contains(&path) {
                continue;
            }
            let schema = schema(&path);
            let command = run(&["get", &schema, "command"])?;
            let command = command.trim().trim_matches('\'');
            if !command.ends_with(action.arguments()) {
                return Ok(true);
            }
            let binding = run(&["get", &schema, "binding"])?;
            found.push((action, sorted(binding.trim().trim_matches('\''))));
        }
    }
    Ok(differs(&found, sets, |combo| sorted(&combo.for_gnome())))
}

/// Something of GNOME's that already uses one of the combinations.
pub fn conflict(run: Run<'_>, hotkeys: &Hotkeys) -> Option<DesktopError> {
    let (_, combo, by) = taken(run, hotkeys).into_iter().next()?;
    Some(DesktopError::HotkeyTaken { combo, by })
}

/// Each of these combinations that something else uses, and what that is.
pub fn taken(run: Run<'_>, hotkeys: &Hotkeys) -> Vec<(Action, String, String)> {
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
        if !ours().any(|path| path == other) {
            let schema = schema(&other);
            let binding = run(&["get", &schema, "binding"]).unwrap_or_default();
            let name = run(&["get", &schema, "name"]).unwrap_or_default();
            let name = name.trim().trim_matches('\'');
            lines += &format!("custom {name} {binding}\n");
        }
    }
    let user = |(action, combo): (Action, &super::Combo)| {
        let line = lines.lines().find(|line| taken(combo, line))?;
        let mut words = line.split(' ').skip(1);
        let by = match line.starts_with("custom ") {
            true => line.split('\'').next().unwrap_or_default().trim(),
            false => words.next().unwrap_or_default(),
        };
        Some((action, combo.to_string(), format!("GNOME ({by})")))
    };
    hotkeys.all().filter_map(user).collect()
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
    let mut set = Vec::new();
    for (action, combo) in hotkeys.all() {
        let path = path(action);
        let schema = schema(&path);
        // GNOME splits it into words as a shell does.
        let command = format!(
            "{} {}",
            quoted_for_shell(&program.to_string_lossy()),
            action.arguments()
        );
        let binding = combo.for_gnome();
        for (key, value) in [
            ("name", action.title()),
            ("command", &command),
            ("binding", &binding),
        ] {
            run(&["set", &schema, key, &quoted(value)])?;
        }
        if !paths.contains(&path) {
            paths.push(path.clone());
        }
        set.push(path);
    }
    let old: Vec<_> = ours()
        .filter(|path| paths.contains(path) && !set.contains(path))
        .collect();
    paths.retain(|path| !old.contains(path));
    // Last, so that no half-written one is ever active.
    set_list(run, &paths)?;
    reset(run, &old)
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
    let ours: Vec<_> = ours().collect();
    let mut paths = listed(run)?;
    let before = paths.len();
    paths.retain(|path| !ours.contains(path));
    if paths.len() == before {
        return Ok(false);
    }
    set_list(run, &paths)?;
    reset(run, &ours)?;
    Ok(true)
}

fn reset(run: Run<'_>, paths: &[String]) -> Result<(), DesktopError> {
    for path in paths {
        run(&["reset-recursively", &schema(path)])?;
    }
    Ok(())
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
        let command = run(&["get", &schema(&path(Action::AddFiles)), "command"]).unwrap();
        assert_eq!(
            command,
            r"'\'/home/an o\'\\\'\'neil/murmur\' copy --add --notify'".to_owned() + "\n"
        );
        let binding = run(&["get", &schema(&path(Action::Window)), "binding"]).unwrap();
        assert_eq!(binding, "'<Control><Alt><Super>m'\n");
        assert!(remove(&run).unwrap());
        assert_eq!(*fake.0.borrow(), {
            let mut expected = before;
            let list = (KEYS.to_owned(), LIST.to_owned());
            expected.insert(list, format!("{other}\n"));
            expected
        });
    }

    #[test]
    fn a_key_that_was_changed_in_the_settings_is_seen() {
        let fake = Fake::default();
        let run = |arguments: &[&str]| fake.run(arguments);
        let keys = Hotkeys::default();
        let sets = keys.written(&[]);
        install(&run, &keys, Path::new("/bin/murmur")).unwrap();
        assert!(!is_edited(&run, &sets).unwrap());
        let paste = schema(&path(Action::History));
        // Written in another way, it is the same.
        run(&["set", &paste, "binding", "'<Super><Primary><Alt>V'"]).unwrap();
        assert!(!is_edited(&run, &sets).unwrap());
        run(&["set", &paste, "binding", "'<Super>F9'"]).unwrap();
        assert!(is_edited(&run, &sets).unwrap());
        install(&run, &keys, Path::new("/bin/murmur")).unwrap();
        run(&["set", &paste, "command", "'mine'"]).unwrap();
        assert!(is_edited(&run, &sets).unwrap());
        install(&run, &keys, Path::new("/bin/murmur")).unwrap();
        let mut left = listed(&run).unwrap();
        left.pop();
        set_list(&run, &left).unwrap();
        assert!(is_edited(&run, &sets).unwrap());
    }

    #[test]
    fn the_second_set_of_older_versions_goes() {
        let fake = Fake::default();
        let run = |arguments: &[&str]| fake.run(arguments);
        let old: Vec<_> = ours().collect();
        set_list(&run, &old).unwrap();
        for path in &old {
            run(&["set", &schema(path), "binding", "'<Control><Alt><Shift>v'"]).unwrap();
        }
        install(&run, &Hotkeys::default(), Path::new("/bin/murmur")).unwrap();
        assert_eq!(listed(&run).unwrap().len(), 4);
        let rest = fake.0.borrow();
        assert!(!rest.values().any(|value| value.contains("<Shift>")));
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
            "['<Super>h', '<Super><Primary><Alt>v']",
        ])
        .unwrap();
        let error = install(&run, &Hotkeys::default(), Path::new("/bin/murmur")).unwrap_err();
        let DesktopError::HotkeyTaken { combo, by } = error else {
            panic!("{error:?}");
        };
        assert_eq!(
            (combo.as_str(), by.as_str()),
            ("Ctrl+Alt+Super+V", "GNOME (minimize)")
        );
        assert!(!are_installed(&run));
    }
}
