//! Hotkeys, window rule and autostart for i3, in a file of their own.
//!
//! The user's config is changed in one case only: if it does not include
//! `config.d`, a marked `include` line is added at its end, after a backup.
//! [`remove`] takes out exactly what was added. Including files needs i3 4.20.

mod parse;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{
    DesktopError, files,
    hotkeys::{Action, Combo, Hotkeys},
};
pub use parse::{Binding, Folders};

/// First line of the generated file. It marks the file as murmur's.
const MARK: &str = "# Written by murmur, which replaces changes made here.";
const FOLDER_MARK: &str = "# murmur also created this folder.";
const BLOCK_START: &str = "\n# >>> added by murmur\n";
const BLOCK_END: &str = "# <<< added by murmur\n";

/// What to set up.
#[derive(Debug, Clone)]
pub struct Setup {
    pub hotkeys: Hotkeys,
    /// Arguments after the program, by action.
    pub commands: Commands,
    /// The full path of the murmur program.
    pub program: PathBuf,
    /// Arguments to run when i3 starts, if no service starts the daemon.
    pub autostart: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Commands {
    pub send_clipboard: String,
    pub history: String,
    pub window: String,
}

impl Commands {
    fn get(&self, action: Action) -> &str {
        match action {
            Action::SendClipboard => &self.send_clipboard,
            Action::History => &self.history,
            Action::Window => &self.window,
        }
    }
}

/// Something else that uses one of the combinations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub action: Action,
    pub combo: Combo,
    pub with: With,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum With {
    Binding(Binding),
    /// Its shortcuts for a stream, which i3 would catch first.
    Moonlight,
}

impl Conflict {
    /// Whether both cannot work. Otherwise it is only good to know.
    pub fn is_blocking(&self) -> bool {
        matches!(&self.with, With::Binding(binding) if binding.mode.is_none())
    }

    /// What uses the combination, on one line.
    pub fn describe(&self) -> String {
        match &self.with {
            With::Binding(binding) => {
                let mode = match &binding.mode {
                    Some(mode) => format!(" in mode {mode:?}"),
                    None => String::new(),
                };
                let command = crate::text::one_line(&binding.command, 60);
                let file = binding.file.display();
                format!("{command:?}{mode} ({file}:{})", binding.line)
            }
            With::Moonlight => "Moonlight, while its keyboard capture is off".into(),
        }
    }
}

/// What [`apply`] will do. Making a plan changes nothing.
#[derive(Debug, Clone)]
pub struct Plan {
    pub file: PathBuf,
    pub contents: String,
    /// The line to add to the config, if the file is not included yet.
    pub include: Option<String>,
    pub conflicts: Vec<Conflict>,
    config: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub changed: Vec<PathBuf>,
    pub backups: Vec<PathBuf>,
}

fn generated_file(config: &Path) -> PathBuf {
    let folder = config.parent().unwrap_or(Path::new("/"));
    folder.join("config.d").join("murmur.conf")
}

/// Works out the file and all conflicts for a config found with
/// [`Folders::i3_config`].
pub fn plan(config: &Path, folders: &Folders, setup: &Setup) -> Result<Plan, DesktopError> {
    setup.hotkeys.validate()?;
    let file = generated_file(config);
    let existing = parse::read(config, folders, &file)?;
    let include = (!existing.includes(&file)).then(|| {
        // Relative to the config, so that it survives a renamed home folder.
        "include config.d/murmur.conf".to_owned()
    });
    Ok(Plan {
        contents: render(setup)?,
        conflicts: conflicts(&setup.hotkeys, &existing),
        file,
        include,
        config: config.to_owned(),
    })
}

fn conflicts(hotkeys: &Hotkeys, existing: &parse::Config) -> Vec<Conflict> {
    let mut found = Vec::new();
    for action in Action::ALL {
        let combo = hotkeys.get(action);
        let conflict = |with| Conflict {
            action,
            combo: combo.clone(),
            with,
        };
        let same = existing.bindings.iter().filter(|b| b.combo == *combo);
        found.extend(same.map(|binding| conflict(With::Binding(binding.clone()))));
        if existing.mentions_moonlight && is_moonlight(combo) {
            found.push(conflict(With::Moonlight));
        }
    }
    found
}

/// Moonlight's own shortcuts are Ctrl+Alt+Shift and one of these letters.
fn is_moonlight(combo: &Combo) -> bool {
    let shortcuts = "Q Z X S M V D C L E";
    shortcuts.split(' ').any(|key| {
        format!("Ctrl+Alt+Shift+{key}")
            .parse()
            .is_ok_and(|shortcut: Combo| shortcut == *combo)
    })
}

fn render(setup: &Setup) -> Result<String, DesktopError> {
    let command = |arguments: &str| {
        let command = format!("{} {arguments}", setup.program.display());
        // Both i3 and the shell read this line, so nothing they treat
        // specially may be in it.
        let plain = |c: char| c.is_ascii_alphanumeric() || "/._- ".contains(c);
        let program = setup.program.to_string_lossy();
        if !program.starts_with('/') || program.contains(' ') || !command.chars().all(plain) {
            return Err(DesktopError::UnsafeCommand(command));
        }
        Ok(command.trim_end().to_owned())
    };
    let mut text = format!("{MARK}\n# To remove it, run `murmur hotkeys remove`.\n\n");
    for action in Action::ALL {
        let combo = setup.hotkeys.get(action).for_i3();
        let command = command(setup.commands.get(action))?;
        text.push_str(&format!("# {action}\n"));
        text.push_str(&format!("bindsym {combo} exec --no-startup-id {command}\n"));
    }
    text.push_str("\nfor_window [class=\"^murmur$\"] floating enable\n");
    if let Some(arguments) = &setup.autostart {
        let command = command(arguments)?;
        text.push_str(&format!("\nexec --no-startup-id {command}\n"));
    }
    Ok(text)
}

fn is_ours(contents: &[u8]) -> bool {
    contents.starts_with(MARK.as_bytes())
}

/// Writes the file, and the include line if needed. Fails without changing
/// anything if a combination is taken or the file is not murmur's. Doing it
/// again with the same plan changes nothing. i3 uses it after a reload.
pub fn apply(plan: &Plan) -> Result<Changes, DesktopError> {
    if let Some(conflict) = plan.conflicts.iter().find(|c| c.is_blocking()) {
        return Err(DesktopError::HotkeyTaken {
            combo: conflict.combo.to_string(),
            by: conflict.describe(),
        });
    }
    let mut changes = Changes::default();
    let existing = files::read(&plan.file)?;
    if existing.as_deref().is_some_and(|old| !is_ours(old)) {
        return Err(DesktopError::NotOurs(plan.file.clone()));
    }
    // Backups go beside the config: in config.d, i3 might read them.
    let beside = plan.config.parent().unwrap_or(Path::new("/"));
    let folder = plan.file.parent().unwrap_or(beside);
    let mut contents = plan.contents.clone();
    let made_folder = match &existing {
        Some(old) => String::from_utf8_lossy(old).contains(FOLDER_MARK),
        None => match fs::create_dir(folder) {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => false,
            Err(error) => return Err(DesktopError::file(folder, &error)),
        },
    };
    if made_folder {
        contents = contents.replacen(MARK, &format!("{MARK}\n{FOLDER_MARK}"), 1);
    }
    if existing.as_deref() != Some(contents.as_bytes()) {
        if existing.is_some() {
            changes.backups.push(files::back_up(&plan.file, beside)?);
        }
        files::write(&plan.file, contents.as_bytes())?;
        changes.changed.push(plan.file.clone());
    }

    if let Some(line) = &plan.include {
        let mut config = files::read(&plan.config)?.ok_or(DesktopError::NoI3Config)?;
        if find_block(&config).is_none() {
            changes.backups.push(files::back_up(&plan.config, beside)?);
            config.extend(format!("{BLOCK_START}{line}\n{BLOCK_END}").bytes());
            files::write(&plan.config, &config)?;
            changes.changed.push(plan.config.clone());
        }
    }
    Ok(changes)
}

/// Start and end of the added block.
fn find_block(config: &[u8]) -> Option<(usize, usize)> {
    let find = |text: &str, from: usize| {
        let rest = config.get(from..)?;
        let at = rest
            .windows(text.len())
            .position(|w| w == text.as_bytes())?;
        Some(from + at)
    };
    let start = find(BLOCK_START, 0)?;
    let end = find(BLOCK_END, start)? + BLOCK_END.len();
    Some((start, end))
}

/// Takes out everything [`apply`] added and nothing else. Backups stay.
pub fn remove(config: &Path) -> Result<Changes, DesktopError> {
    let mut changes = Changes::default();
    // First the include line, so that i3 never looks for a missing file.
    if let Some(mut contents) = files::read(config)?
        && let Some((start, end)) = find_block(&contents)
    {
        let beside = config.parent().unwrap_or(Path::new("/"));
        changes.backups.push(files::back_up(config, beside)?);
        contents.drain(start..end);
        files::write(config, &contents)?;
        changes.changed.push(config.to_owned());
    }
    let file = generated_file(config);
    if let Some(contents) = files::read(&file)? {
        if !is_ours(&contents) {
            return Err(DesktopError::NotOurs(file));
        }
        fs::remove_file(&file).map_err(|error| DesktopError::file(&file, &error))?;
        if String::from_utf8_lossy(&contents).contains(FOLDER_MARK)
            && let Some(folder) = file.parent()
        {
            // Fails if the user has added files to it, which is right.
            let _ = fs::remove_dir(folder);
        }
        changes.changed.push(file);
    }
    Ok(changes)
}
