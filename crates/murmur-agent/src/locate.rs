//! Finds the `claude` command. It is often in a folder that only the Human's
//! own shell knows, above all on a Mac.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

/// Starting somebody's shell runs whatever is in its startup files.
const PATIENCE: Duration = Duration::from_secs(5);

const NAMES: &[&str] = if cfg!(windows) {
    // npm installs a script there.
    &["claude.exe", "claude.cmd"]
} else {
    &["claude"]
};

/// Where the installers for Claude Code and Node put programs.
fn usual(home: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<_> = [
        ".local/bin",
        ".claude/local",
        ".npm-global/bin",
        ".bun/bin",
        ".volta/bin",
        ".local/share/pnpm",
        "Library/pnpm",
        "AppData/Roaming/npm",
    ]
    .iter()
    .map(|folder| home.join(folder))
    .collect();
    if cfg!(unix) {
        folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    folders
}

fn first(folders: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    let mut found = folders
        .into_iter()
        .flat_map(|folder| NAMES.iter().map(move |name| folder.join(name)));
    found.find(|program| program.is_file())
}

/// Looks on the PATH and in the usual folders.
pub fn find_claude() -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let on_path: Vec<_> = env::split_paths(&path).collect();
    first(on_path).or_else(|| first(usual(&env::home_dir()?)))
}

/// Also asks the Human's shell, which can take a moment.
pub fn find_thoroughly() -> Option<PathBuf> {
    find_claude().or_else(ask_shell)
}

fn ask_shell() -> Option<PathBuf> {
    let shell = env::var_os("SHELL").filter(|_| cfg!(unix))?;
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut ask = Command::new(shell);
        ask.args(["-lic", "command -v claude"]);
        let _ = send.send(ask.stdin(Stdio::null()).stderr(Stdio::null()).output());
    });
    let said = receive.recv_timeout(PATIENCE).ok()?.ok()?;
    // Startup files may print something too.
    let said = String::from_utf8(said.stdout).ok()?;
    let mut lines = said.lines().rev().map(|line| PathBuf::from(line.trim()));
    lines.find(|line| line.is_absolute() && line.is_file())
}

/// Whether Claude Code has murmur's plugin, by its own list.
pub fn is_plugin_installed() -> bool {
    let set = env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let folder = set.or_else(|| Some(env::home_dir()?.join(".claude")));
    folder.is_some_and(|folder| is_listed(&folder))
}

/// The folders that the Human accepted in Claude Code, by its own list. It also
/// trusts everything in them. Empty if the list has a form not known here.
pub fn trusted_folders() -> Vec<PathBuf> {
    trusted_in(&own_list())
}

/// The folders where somebody worked with Claude Code, the last one first. Empty if
/// its list has a form not known here.
pub fn recent_folders() -> Vec<PathBuf> {
    let set = env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let talks = set.or_else(|| Some(env::home_dir()?.join(".claude")));
    let talks = talks.unwrap_or_default().join("projects");
    recent_in(&own_list(), &talks)
}

fn own_list() -> Vec<u8> {
    let set = env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let folder = set.or_else(env::home_dir).unwrap_or_default();
    fs::read(folder.join(".claude.json")).unwrap_or_default()
}

/// Claude Code keeps the conversations of a folder in one that is called like it,
/// with a hyphen for every sign that is no letter or digit.
fn recent_in(list: &[u8], talks: &Path) -> Vec<PathBuf> {
    let list: serde_json::Value = serde_json::from_slice(list).unwrap_or_default();
    let folders = list["projects"].as_object().into_iter().flatten();
    let mut found: Vec<_> = folders
        .filter_map(|(folder, _)| {
            let is_plain = |c: char| c.is_ascii_alphanumeric();
            let name = folder.replace(|c| !is_plain(c), "-");
            let used = fs::metadata(talks.join(name)).ok()?.modified().ok()?;
            Some((used, PathBuf::from(folder)))
        })
        .collect();
    found.sort_by(|one, other| other.cmp(one));
    found.into_iter().map(|(_, folder)| folder).collect()
}

fn trusted_in(list: &[u8]) -> Vec<PathBuf> {
    let list: serde_json::Value = serde_json::from_slice(list).unwrap_or_default();
    let projects = list["projects"].as_object().into_iter().flatten();
    let accepted = projects.filter(|(_, about)| about["hasTrustDialogAccepted"] == true);
    accepted.map(|(folder, _)| folder.into()).collect()
}

fn is_listed(folder: &Path) -> bool {
    let list = fs::read(folder.join("plugins/installed_plugins.json")).unwrap_or_default();
    let list: serde_json::Value = serde_json::from_slice(&list).unwrap_or_default();
    list["plugins"].get(crate::plugin::PLUGIN).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_is_found_outside_the_path() {
        let home = tempfile::tempdir().unwrap();
        // Whatever this computer has elsewhere comes later.
        let own = |home: &Path| first(usual(home).into_iter().filter(|f| f.starts_with(home)));
        assert_eq!(own(home.path()), None);
        let folder = home.path().join(".claude/local");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(NAMES[0]), "").unwrap();
        assert_eq!(own(home.path()), Some(folder.join(NAMES[0])));
    }

    #[test]
    fn only_folders_that_were_accepted_are_trusted() {
        let list = r#"{"projects":{"/a":{"hasTrustDialogAccepted":true},
            "/b":{"hasTrustDialogAccepted":false},"/c":{}}}"#;
        assert_eq!(trusted_in(list.as_bytes()), [PathBuf::from("/a")]);
        for other in ["", "{}", "[]", r#"{"projects":[1]}"#] {
            assert!(trusted_in(other.as_bytes()).is_empty());
        }
    }

    #[test]
    fn the_folder_of_the_last_conversation_comes_first() {
        let talks = tempfile::tempdir().unwrap();
        for (age, name) in [(9, "-code-shop-app"), (1, "-code-web")] {
            fs::create_dir(talks.path().join(name)).unwrap();
            let then = std::time::SystemTime::now() - Duration::from_secs(age * 60);
            // A folder can be opened for writing nowhere, but its time can be set.
            let folder = fs::File::open(talks.path().join(name));
            if folder.and_then(|folder| folder.set_modified(then)).is_err() {
                return;
            }
        }
        let list = r#"{"projects":{"/code/shop.app":{},"/code/web":{},"/never":{}}}"#;
        assert_eq!(
            recent_in(list.as_bytes(), talks.path()),
            [PathBuf::from("/code/web"), "/code/shop.app".into()]
        );
        assert!(recent_in(b"[]", talks.path()).is_empty());
    }

    #[test]
    fn the_plugin_is_found_in_the_list_of_claude_code() {
        let folder = tempfile::tempdir().unwrap();
        assert!(!is_listed(folder.path()));
        fs::create_dir(folder.path().join("plugins")).unwrap();
        let list = folder.path().join("plugins/installed_plugins.json");
        fs::write(&list, r#"{"version":2,"plugins":{"other@x":[]}}"#).unwrap();
        assert!(!is_listed(folder.path()));
        fs::write(&list, r#"{"version":2,"plugins":{"murmur@murmur":[{}]}}"#).unwrap();
        assert!(is_listed(folder.path()));
    }
}
