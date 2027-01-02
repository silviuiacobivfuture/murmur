//! Whether the Human changed the file that murmur wrote, see `hotkeys::edited`.

use std::path::Path;

use super::{FOLDER_MARK, KEPT, MARK, generated_file, is_ours};
use crate::{
    DesktopError, files,
    hotkeys::{Action, Sets, edited::differs},
};

/// The comments of all versions.
const COMMENTS: [&str; 9] = [
    MARK,
    KEPT,
    FOLDER_MARK,
    "# To remove it, run `murmur hotkeys remove`.",
    "# send clipboard",
    "# add files",
    "# add",
    "# clipboard history",
    "# open window",
];
const WINDOW: &str = "for_window [class=\"^murmur$\"] floating enable";
const RUN: &str = "exec --no-startup-id ";

/// Whether the file beside `config` says anything else than one of these sets. Every version
/// wrote the same lines, only the keys and the path of the program differ. `false` without a
/// file.
pub fn is_edited(config: &Path, sets: &Sets) -> Result<bool, DesktopError> {
    let Some(contents) = files::read(&generated_file(config))? else {
        return Ok(false);
    };
    let text = String::from_utf8_lossy(&contents);
    let mut found = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if COMMENTS.contains(&line) || line == WINDOW || is_start(line) {
            continue;
        }
        let Some(key) = key(line) else {
            return Ok(true);
        };
        found.push(key);
    }
    Ok(!is_ours(&contents) || differs(&found, sets, |combo| combo.for_i3()))
}

/// The line that starts the desktop part.
fn is_start(line: &str) -> bool {
    let program = line.strip_prefix(RUN);
    program
        .and_then(|rest| rest.strip_suffix(" desktop"))
        .is_some_and(is_program)
}

/// A path, as `render` lets it into the file.
fn is_program(path: &str) -> bool {
    path.starts_with('/') && !path.contains(' ')
}

fn key(line: &str) -> Option<(Action, String)> {
    let (combo, command) = line.strip_prefix("bindsym ")?.split_once(' ')?;
    let (program, arguments) = command.strip_prefix(RUN)?.split_once(' ')?;
    let action = Action::ALL
        .into_iter()
        .find(|it| it.arguments() == arguments)?;
    is_program(program).then(|| (action, combo.to_owned()))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{
        hotkeys::Hotkeys,
        i3::{Setup, render},
    };

    #[test]
    fn only_what_a_version_wrote_is_not_edited() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config");
        let sets = Hotkeys::default().written(&[]);
        assert!(!is_edited(&config, &sets).unwrap(), "there is no file");
        let text = render(&Setup {
            hotkeys: Hotkeys::default(),
            program: "/opt/murmur".into(),
            autostart: Some("desktop".into()),
        });
        let text = text.unwrap();
        fs::create_dir(home.path().join("config.d")).unwrap();
        let edited = |text: &str| {
            fs::write(generated_file(&config), text).unwrap();
            is_edited(&config, &sets).unwrap()
        };
        assert!(!edited(&text));
        assert!(!edited(&text.replace("# add\n", "# add files\n")));
        assert!(!edited(
            &text.replace(MARK, &format!("{MARK}\n{FOLDER_MARK}"))
        ));
        // Each of these is a change of the Human.
        let without: Vec<_> = text
            .lines()
            .filter(|line| !line.contains("paste"))
            .collect();
        for other in [
            text.replace("Mod4+v ", "Mod4+p "),
            text.replace("paste --notify", "paste --notify && beep"),
            format!("{text}bindsym Mod4+x exec mine\n"),
            format!("{text}# mine\n"),
            without.join("\n"),
            text.replace(MARK, "# mine"),
        ] {
            assert!(edited(&other), "{other}");
        }
    }

    #[test]
    fn the_second_set_of_0_8_belongs_to_what_was_written() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config");
        let also = (Action::History, "Ctrl+Alt+Shift+V".parse().unwrap());
        let mut text = render(&Setup {
            hotkeys: Hotkeys::default(),
            program: "/opt/murmur".into(),
            autostart: None,
        })
        .unwrap();
        text += "bindsym Ctrl+Mod1+Shift+v exec --no-startup-id /opt/murmur paste --notify\n";
        fs::create_dir(home.path().join("config.d")).unwrap();
        fs::write(generated_file(&config), text).unwrap();
        let keys = Hotkeys::default();
        assert!(is_edited(&config, &keys.written(&[])).unwrap());
        assert!(!is_edited(&config, &keys.written(&[also])).unwrap());
    }
}
