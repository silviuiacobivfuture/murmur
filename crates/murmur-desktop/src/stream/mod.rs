//! Moonlight shows another computer, where Sunshine runs. It keeps some keys for itself, so
//! murmur finds out which of its keys can work. It only reads, and changes nothing of them.

#[cfg(any(target_os = "linux", test))]
use std::path::{Path, PathBuf};
mod shown;

#[cfg(any(not(target_os = "linux"), test))]
use std::process::Command;

pub use shown::shown;

/// When Moonlight sends keys on that the desktop uses itself, such as those with Super. Its
/// settings call it "Capture system keyboard shortcuts".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capture {
    Off,
    FullScreen,
    Always,
}

impl Capture {
    /// The number in the settings. Moonlight takes what it does not know as off.
    fn of(number: &str) -> Self {
        match number.trim().trim_start_matches("0x") {
            "1" => Self::FullScreen,
            "2" => Self::Always,
            _ => Self::Off,
        }
    }
}

/// In its command line, which counts more.
fn told(word: &str) -> Option<Capture> {
    Some(match word {
        "never" => Capture::Off,
        "fullscreen" => Capture::FullScreen,
        "always" => Capture::Always,
        _ => return None,
    })
}

const NAME: &str = "capturesyskeys";
/// Where Sunshine sends the picture from. The port is open only during a stream.
const PICTURE: u16 = 47998;

/// What Moonlight is set to here. `None` if nobody has used it on this computer.
pub fn moonlight() -> Option<Capture> {
    let now = shown::captures().and_then(|word| told(&word));
    now.or_else(set)
}

fn set() -> Option<Capture> {
    #[cfg(target_os = "linux")]
    {
        let home = std::env::home_dir()?;
        let set = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let config = set.filter(|folder| folder.is_absolute());
        in_files(&home, &config.unwrap_or_else(|| home.join(".config")))
    }
    #[cfg(target_os = "macos")]
    {
        const DOMAIN: &str = "com.moonlight-stream.Moonlight";
        let all = output("defaults", &["read", DOMAIN])?;
        Some(in_list(&all))
    }
    #[cfg(windows)]
    {
        const KEY: &str = r"HKCU\Software\Moonlight Game Streaming Project\Moonlight";
        let all = output("reg", &["query", KEY])?;
        Some(in_list(&all))
    }
}

/// Whether somebody looks at this computer through Moonlight now. With another port than the
/// usual one, murmur does not see it.
pub fn is_streamed() -> bool {
    #[cfg(target_os = "linux")]
    return ["/proc/net/udp", "/proc/net/udp6"].iter().any(|table| {
        let table = std::fs::read_to_string(table);
        table.is_ok_and(|table| has_port(&table, PICTURE))
    });
    #[cfg(not(target_os = "linux"))]
    {
        let asked: &[&str] = match cfg!(windows) {
            true => &["-an", "-p", "UDP"],
            false => &["-an", "-p", "udp"],
        };
        output("netstat", asked).is_some_and(|list| is_listed(&list, PICTURE))
    }
}

#[cfg(any(target_os = "linux", test))]
fn in_files(home: &Path, config: &Path) -> Option<Capture> {
    const FILE: &str = "Moonlight Game Streaming Project/Moonlight.conf";
    let flatpak = home.join(".var/app/com.moonlight_stream.Moonlight/config");
    let files = [config.join(FILE), flatpak.join(FILE)].into_iter();
    // Of two installations, the one that was used last.
    let changed = |file: &PathBuf| std::fs::metadata(file).and_then(|it| it.modified()).ok();
    let (_, file) = files
        .filter_map(|file| Some((changed(&file)?, file)))
        .max()?;
    let text = std::fs::read_to_string(file).ok()?;
    let value = text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == NAME).then_some(value)
    });
    Some(value.map_or(Capture::Off, Capture::of))
}

/// From what `defaults` of macOS and `reg` of Windows print.
#[cfg(any(not(target_os = "linux"), test))]
fn in_list(all: &str) -> Capture {
    let line = all.lines().find(|line| line.trim().starts_with(NAME));
    let last = line.and_then(|line| line.trim_end_matches(';').split_whitespace().last());
    last.map_or(Capture::Off, Capture::of)
}

/// From the kernel's own table, with the ports as hexadecimal numbers.
#[cfg(any(target_os = "linux", test))]
fn has_port(table: &str, port: u16) -> bool {
    let end = format!(":{port:04X}");
    let local = |line: &str| line.split_whitespace().nth(1).map(str::to_owned);
    table.lines().filter_map(local).any(|at| at.ends_with(&end))
}

/// macOS writes `*.47998`, and Windows `0.0.0.0:47998`.
#[cfg(any(not(target_os = "linux"), test))]
fn is_listed(list: &str, port: u16) -> bool {
    let ends = [format!(".{port}"), format!(":{port}")];
    let is_it = |word: &str| ends.iter().any(|end| word.ends_with(end.as_str()));
    let is_udp = |line: &&str| line.trim().to_lowercase().starts_with("udp");
    list.lines()
        .filter(is_udp)
        .any(|line| line.split_whitespace().skip(1).any(is_it))
}

#[cfg(any(not(target_os = "linux"), test))]
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn output(program: &str, arguments: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(arguments);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    let output = command.output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    output.status.success().then_some(text)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_settings_of_moonlight_are_read_where_it_keeps_them() {
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join(".config");
        let look = || in_files(home.path(), &config);
        assert_eq!(look(), None);
        let flatpak = home
            .path()
            .join(".var/app/com.moonlight_stream.Moonlight/config");
        let folder = flatpak.join("Moonlight Game Streaming Project");
        fs::create_dir_all(&folder).unwrap();
        for (text, expected) in [
            // Never changed there, so it is not in the file.
            ("[General]\nwidth=1920\n", Capture::Off),
            ("[General]\ncapturesyskeys=0\n", Capture::Off),
            ("[General]\ncapturesyskeys=1\n", Capture::FullScreen),
            ("[General]\ncapturesyskeys=2\nfps=60\n", Capture::Always),
        ] {
            fs::write(folder.join("Moonlight.conf"), text).unwrap();
            assert_eq!(look(), Some(expected), "{text}");
        }
    }

    #[test]
    fn the_lists_of_other_systems_are_read() {
        let mac = "{\n    bitrate = 20000;\n    capturesyskeys = 2;\n}\n";
        assert_eq!(in_list(mac), Capture::Always);
        let windows =
            "HKEY_CURRENT_USER\\Software\\x\r\n    capturesyskeys    REG_DWORD    0x1\r\n";
        assert_eq!(in_list(windows), Capture::FullScreen);
        assert_eq!(in_list("{\n}\n"), Capture::Off);
    }

    #[test]
    fn a_stream_is_seen_by_its_port() {
        let table = "  sl  local_address rem_address   st\n\
                     77: 00000000:BB7E 00000000:0000 07 00000000:00000000\n";
        assert!(has_port(table, PICTURE));
        // Another computer's port is no stream of this one.
        let other = "sl local rem\n 7: 0100007F:1234 0100007F:BB7E 01\n";
        assert!(!has_port(other, PICTURE));
        assert!(is_listed("udp4  0  0  *.47998   *.*\n", PICTURE));
        assert!(is_listed("  UDP    0.0.0.0:47998   *:*\r\n", PICTURE));
        assert!(!is_listed("  UDP    0.0.0.0:47999   *:*\r\n", PICTURE));
    }
}
