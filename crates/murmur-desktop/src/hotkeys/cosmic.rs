//! Custom shortcuts of the COSMIC desktop. It keeps them in one file, which its
//! settings write as well, and uses changes at once.

use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{Action, Combo, Hotkeys, Sets, edited::differs};
use crate::{DesktopError, files, i3::Changes};

const FILE: &str = "cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom";

/// In the folder for configuration, usually `~/.config`.
pub fn file(config: &Path) -> PathBuf {
    config.join(FILE)
}

/// The shortcuts in the file, each as it is written there. It is a map in RON,
/// and only its outermost commas separate them.
fn entries(text: &str) -> Option<Vec<&str>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(Vec::new());
    }
    let inside = text.strip_prefix('{')?.strip_suffix('}')?;
    let (mut entries, mut start, mut depth) = (Vec::new(), 0, 0_u32);
    let (mut in_text, mut escaped) = (false, false);
    for (at, c) in inside.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if in_text => escaped = true,
            '"' => in_text = !in_text,
            _ if in_text => {}
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                entries.push(inside[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    entries.push(inside[start..].trim());
    entries.retain(|entry| !entry.is_empty());
    (depth == 0 && !in_text).then_some(entries)
}

/// COSMIC's settings keep the command, but not comments.
fn is_ours(entry: &str) -> bool {
    action(entry).is_some()
}

/// What one of murmur's own does.
fn action(entry: &str) -> Option<Action> {
    let (_, command) = entry.rsplit_once("Spawn(")?;
    let command = command.trim_end_matches([')', '"', ' ']);
    let mut all = Action::ALL
        .into_iter()
        .filter(|_| command.contains("murmur"));
    all.find(|action| command.ends_with(action.arguments()))
}

/// Whether the Human changed them in the settings of COSMIC, see `hotkeys::edited`.
pub fn is_edited(config: &Path, sets: &Sets) -> Result<bool, DesktopError> {
    let path = file(config);
    let text = read(&path)?;
    let all = entries(&text).ok_or_else(|| unreadable(&path))?;
    let ours = all
        .iter()
        .filter_map(|entry| Some((action(entry)?, combination(entry))));
    let ours: Vec<_> = ours.collect();
    Ok(differs(&ours, sets, |combo| {
        combination(&combo.for_cosmic())
    }))
}

/// The parts of a key combination, in any order and spacing.
fn combination(entry: &str) -> Option<(Vec<String>, String)> {
    let after = |name: &str| {
        let (_, rest) = entry.split_once(name)?;
        rest.trim_start().strip_prefix(':').map(str::trim_start)
    };
    let modifiers = after("modifiers")?.strip_prefix('[')?.split_once(']')?.0;
    let names = modifiers.split(',').map(|name| name.trim().to_owned());
    let mut names: Vec<_> = names.filter(|name| !name.is_empty()).collect();
    names.sort();
    let key = after("key")?.split('"').nth(1)?;
    Some((names, key.to_lowercase()))
}

fn read(path: &Path) -> Result<String, DesktopError> {
    let text = files::read(path)?.unwrap_or_default();
    String::from_utf8(text).map_err(|error| DesktopError::File {
        path: path.to_owned(),
        detail: error.to_string(),
    })
}

fn unreadable(path: &Path) -> DesktopError {
    DesktopError::File {
        path: path.to_owned(),
        detail: "it is not a list of shortcuts as COSMIC writes it".into(),
    }
}

pub fn are_installed(config: &Path) -> bool {
    let text = read(&file(config)).unwrap_or_default();
    entries(&text).is_some_and(|entries| entries.into_iter().any(is_ours))
}

/// Which of these entries already uses a combination.
fn user(entries: &[&str], combo: &Combo) -> Option<String> {
    let wanted = combination(&combo.for_cosmic());
    let other = entries.iter().find(|entry| combination(entry) == wanted)?;
    let used = other.rsplit_once("):").map_or("", |(_, used)| used);
    Some(format!(
        "COSMIC: {}",
        crate::text::one_line(used.trim(), 60)
    ))
}

/// Whether something else uses it, or the file cannot be understood.
pub fn is_taken(config: &Path, combo: &Combo) -> bool {
    let text = read(&file(config)).unwrap_or_default();
    entries(&text).is_none_or(|mut entries| {
        entries.retain(|entry| !is_ours(entry));
        user(&entries, combo).is_some()
    })
}

/// Sets them all. Other shortcuts stay as they are written.
pub fn install(config: &Path, hotkeys: &Hotkeys, program: &Path) -> Result<Changes, DesktopError> {
    hotkeys.validate()?;
    let path = file(config);
    let text = read(&path)?;
    let mut kept = entries(&text).ok_or_else(|| unreadable(&path))?;
    kept.retain(|entry| !is_ours(entry));
    let program = program.to_string_lossy();
    // The shell reads the command.
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._-".contains(c);
    if !program.starts_with('/') || !program.chars().all(is_plain) {
        return Err(DesktopError::UnsafeCommand(program.into_owned()));
    }
    let mut ours = Vec::new();
    for (action, combo) in hotkeys.all() {
        if let Some(by) = user(&kept, combo) {
            return Err(DesktopError::HotkeyTaken {
                combo: combo.to_string(),
                by,
            });
        }
        ours.push(format!(
            "({}, description: Some(\"{}\")): Spawn(\"{program} {}\")",
            combo.for_cosmic(),
            action.title(),
            action.arguments()
        ));
    }
    kept.extend(ours.iter().map(String::as_str));
    write(&path, &text, &kept)
}

/// Takes out murmur's own and nothing else.
pub fn remove(config: &Path) -> Result<Changes, DesktopError> {
    let path = file(config);
    let text = read(&path)?;
    let mut kept = entries(&text).ok_or_else(|| unreadable(&path))?;
    let before = kept.len();
    kept.retain(|entry| !is_ours(entry));
    if kept.len() == before {
        return Ok(Changes::default());
    }
    write(&path, &text, &kept)
}

fn write(path: &Path, before: &str, entries: &[&str]) -> Result<Changes, DesktopError> {
    let mut text = String::from("{\n");
    for entry in entries {
        text += &format!("    {entry},\n");
    }
    text += "}\n";
    let mut changes = Changes::default();
    if text == before {
        return Ok(changes);
    }
    let folder = path.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(folder).map_err(|error| DesktopError::file(folder, &error))?;
    if !before.is_empty() {
        // Not in this folder, where COSMIC takes every file for a setting.
        let above = folder.parent().unwrap_or(folder);
        changes.backups.push(files::back_up(path, above)?);
    }
    files::write(path, text.as_bytes())?;
    changes.changed.push(path.to_owned());
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEIRS: &str = r#"{
    (
        modifiers: [
            Super,
            Shift,
        ],
        key: "s",
        description: Some("Shot, \"quick\" {one}"),
    ): Spawn("flameshot gui"),
    (modifiers: [Super], key: "Escape"): System(LockScreen),
}
"#;

    #[test]
    fn ours_are_added_and_taken_out_and_others_stay() {
        let config = tempfile::tempdir().unwrap();
        let path = file(config.path());
        let program = Path::new("/home/ann/.local/bin/murmur");
        // Also where there is no file yet.
        install(config.path(), &Hotkeys::default(), program).unwrap();
        assert!(are_installed(config.path()));
        fs::write(&path, THEIRS).unwrap();
        assert!(!are_installed(config.path()));

        let changes = install(config.path(), &Hotkeys::default(), program).unwrap();
        assert_eq!((changes.changed.len(), changes.backups.len()), (1, 1));
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(entries(&text).unwrap().len(), 6);
        assert!(text.contains(
            r#"(modifiers: [Ctrl, Alt, Super], key: "c", description: Some("murmur: share what you copied")): Spawn("/home/ann/.local/bin/murmur copy --notify"),"#
        ));
        // Doing it again changes nothing.
        let again = install(config.path(), &Hotkeys::default(), program).unwrap();
        assert_eq!(again, Changes::default());

        // A key that the Human changed there is theirs.
        let sets = Hotkeys::default().written(&[]);
        assert!(!is_edited(config.path(), &sets).unwrap());
        fs::write(&path, text.replace("key: \"v\"", "key: \"F9\"")).unwrap();
        assert!(is_edited(config.path(), &sets).unwrap());
        fs::write(&path, &text).unwrap();

        remove(config.path()).unwrap();
        let left = fs::read_to_string(&path).unwrap();
        assert_eq!(entries(&left), entries(THEIRS));
        assert_eq!(remove(config.path()).unwrap(), Changes::default());
    }

    #[test]
    fn what_is_taken_or_not_understood_stays_untouched() {
        let config = tempfile::tempdir().unwrap();
        let path = file(config.path());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let program = Path::new("/bin/murmur");
        let mine = r#"{ (key: "V", modifiers: [Super,Alt,Ctrl]): Spawn("x"), }"#;
        for (text, taken) in [(mine, true), ("[1, 2]", false), ("{ (a: \"b) }", false)] {
            fs::write(&path, text).unwrap();
            let error = install(config.path(), &Hotkeys::default(), program).unwrap_err();
            let is_taken = matches!(error, DesktopError::HotkeyTaken { .. });
            assert_eq!(is_taken, taken, "{error:?}");
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        let odd = Path::new("/home/a b/murmur");
        fs::remove_file(&path).unwrap();
        let error = install(config.path(), &Hotkeys::default(), odd).unwrap_err();
        assert!(matches!(error, DesktopError::UnsafeCommand(_)));
    }
}
