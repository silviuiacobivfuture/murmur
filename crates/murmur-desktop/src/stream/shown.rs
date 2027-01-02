//! Which computer Moonlight shows in the window with the focus, and how it was started. Its
//! command line counts more than its settings.

use crate::press::Focus;

/// Moonlight names its window after the computer.
const TITLE: &str = " - Moonlight";
const CAPTURE: &str = "--capture-system-keys";

/// The names or addresses of the computer in the window. Empty if nothing says it.
pub fn shown(focus: &Focus) -> Vec<String> {
    let title = title(focus);
    let title = title.as_deref().and_then(|title| title.strip_suffix(TITLE));
    let own = command(focus).map_or_else(commands, |own| vec![own]);
    // Of two streams, one could be the wrong one.
    let host = match own.as_slice() {
        [own] => host(own),
        _ => None,
    };
    let mut all: Vec<_> = title.into_iter().chain(host).map(str::to_owned).collect();
    all.retain(|name| !name.trim().is_empty());
    all.dedup();
    all
}

/// What the running Moonlight was told about the keys.
pub(super) fn captures() -> Option<String> {
    commands()
        .iter()
        .find_map(|own| capture(own))
        .map(str::to_owned)
}

/// `moonlight stream HOST APP`, with options anywhere.
fn host(command: &[String]) -> Option<&str> {
    let mut after = command.iter().skip_while(|word| *word != "stream").skip(1);
    after
        .find(|word| !word.starts_with('-'))
        .map(String::as_str)
}

fn capture(command: &[String]) -> Option<&str> {
    let mut words = command.iter();
    let word = words.find(|word| word.starts_with(CAPTURE))?;
    match word.strip_prefix(CAPTURE)?.strip_prefix('=') {
        Some(value) => Some(value),
        None => words.next().map(String::as_str),
    }
}

#[cfg(any(not(windows), test))]
fn is_moonlight(command: &[String]) -> bool {
    let program = command.first().map(String::as_str).unwrap_or_default();
    let name = program.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.to_ascii_lowercase();
    // An AppImage has its version in the name.
    name.starts_with("moonlight")
}

#[cfg(target_os = "linux")]
fn read(process: u32) -> Option<Vec<String>> {
    let text = std::fs::read(format!("/proc/{process}/cmdline")).ok()?;
    let words = text
        .split(|byte| *byte == 0)
        .filter(|word| !word.is_empty());
    let words = words.map(|word| String::from_utf8_lossy(word).into_owned());
    Some(words.collect()).filter(|words: &Vec<_>| !words.is_empty())
}

/// Of every Moonlight that runs.
#[cfg(target_os = "linux")]
fn commands() -> Vec<Vec<String>> {
    let Ok(all) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    all.filter_map(|one| one.ok()?.file_name().to_str()?.parse().ok())
        .filter_map(read)
        .filter(|command| is_moonlight(command))
        .collect()
}

#[cfg(target_os = "macos")]
fn commands() -> Vec<Vec<String>> {
    let all = super::output("/bin/ps", &["-axo", "args="]).unwrap_or_default();
    let words = |line: &str| line.split_whitespace().map(str::to_owned).collect();
    let all = all.lines().map(words);
    all.filter(|command: &Vec<_>| is_moonlight(command))
        .collect()
}

/// Windows shows no command line without more work, but the title is there.
#[cfg(windows)]
fn commands() -> Vec<Vec<String>> {
    Vec::new()
}

#[cfg(target_os = "linux")]
fn command(focus: &Focus) -> Option<Vec<String>> {
    crate::press::process(focus).and_then(read)
}

#[cfg(not(target_os = "linux"))]
fn command(_focus: &Focus) -> Option<Vec<String>> {
    None
}

#[cfg(any(target_os = "linux", windows))]
fn title(focus: &Focus) -> Option<String> {
    crate::press::title(focus)
}

#[cfg(target_os = "macos")]
fn title(_focus: &Focus) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_says_which_computer_and_which_keys() {
        let words = |line: &str| line.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let usual = words(
            "/usr/bin/moonlight stream 192.0.2.7 Desktop --display-mode windowed \
             --capture-system-keys fullscreen",
        );
        assert!(is_moonlight(&usual));
        assert_eq!(host(&usual), Some("192.0.2.7"));
        assert_eq!(capture(&usual), Some("fullscreen"));
        let other = words("./Moonlight-6.1.0-x86_64.AppImage stream --vsync desk Desktop");
        assert!(is_moonlight(&other));
        assert_eq!((host(&other), capture(&other)), (Some("desk"), None));
        let equal = words("moonlight --capture-system-keys=always");
        assert_eq!((host(&equal), capture(&equal)), (None, Some("always")));
        assert!(!is_moonlight(&words("vim moonlight.conf")));
    }
}
