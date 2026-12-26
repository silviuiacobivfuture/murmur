//! murmur's entry in the list of programs on Linux. Desktops also use it to know
//! who asks for hotkeys and whose window it is.

use std::{fs, path::PathBuf};

use murmur_desktop::hotkeys::portal::APP;

const MARK: &str = "# Written by murmur.";

fn file() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let data = data.filter(|folder| folder.is_absolute());
    let data = data.or_else(|| Some(std::env::home_dir()?.join(".local/share")))?;
    Some(data.join(format!("applications/{APP}.desktop")))
}

/// Everything still works without it, so nothing is said if it fails.
pub(crate) fn write() {
    let Some(file) = file() else {
        return;
    };
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    // Quoted as the specification for these files says.
    let program = program.to_string_lossy();
    if program.contains(['"', '`', '$', '\\', '%', '\n']) {
        return;
    }
    let text = format!(
        "[Desktop Entry]\n{MARK}\nType=Application\nName=murmur\n\
         Comment=Messages, files and clipboard between your agents and machines\n\
         Exec=\"{program}\" ui --notify\nIcon=utilities-terminal\n\
         Categories=Utility;\nStartupWMClass=murmur\n"
    );
    let known = fs::read_to_string(&file).ok();
    let is_theirs = known.as_ref().is_some_and(|known| !known.contains(MARK));
    if is_theirs || known.as_ref() == Some(&text) {
        return;
    }
    if let Some(folder) = file.parent() {
        let _ = fs::create_dir_all(folder);
    }
    let _ = fs::write(file, text);
}

pub(crate) fn remove() {
    if let Some(file) = file()
        && fs::read_to_string(&file).is_ok_and(|known| known.contains(MARK))
    {
        let _ = fs::remove_file(file);
    }
}
