//! One small program of the system for each sound. It gets a file that is gone afterwards,
//! and it never runs for longer than a few seconds.

use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use murmur_proto::Failure;

/// Longer than any sound of murmur.
const PLAYS: Duration = Duration::from_secs(4);
/// For a question about the volume.
const ANSWERS: Duration = Duration::from_millis(300);
const LOOK: Duration = Duration::from_millis(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum System {
    #[cfg_attr(any(target_os = "macos", windows), allow(dead_code))]
    Linux,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Mac,
    #[cfg_attr(not(windows), allow(dead_code))]
    Windows,
}

impl System {
    pub(super) fn here() -> Self {
        #[cfg(target_os = "macos")]
        return Self::Mac;
        #[cfg(windows)]
        return Self::Windows;
        #[cfg(not(any(target_os = "macos", windows)))]
        Self::Linux
    }

    /// Programs that play a file, the best first, with what they want before it.
    fn players(self) -> &'static [(&'static str, &'static [&'static str])] {
        match self {
            // PipeWire, PulseAudio, ALSA and SoX.
            Self::Linux => &[
                ("pw-play", &[]),
                ("paplay", &[]),
                ("aplay", &["-q"]),
                ("play", &["-q"]),
            ],
            Self::Mac => &[("afplay", &[])],
            // The path is in a variable, so nothing in it is read as a command.
            Self::Windows => &[(
                "powershell",
                &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "(New-Object Media.SoundPlayer $env:MURMUR_SOUND).PlaySync()",
                ],
            )],
        }
    }
}

struct Found {
    name: &'static str,
    program: PathBuf,
    before: &'static [&'static str],
}

pub(super) struct Player {
    system: System,
    found: Vec<Found>,
    folders: Vec<PathBuf>,
}

fn in_folders(folders: &[PathBuf], name: &str) -> Option<PathBuf> {
    let file = match cfg!(windows) {
        true => format!("{name}.exe"),
        false => name.to_owned(),
    };
    let mut all = folders.iter().filter(|folder| folder.is_absolute());
    all.find_map(|folder| Some(folder.join(&file)).filter(|path| path.is_file()))
}

fn failure(code: &str, message: &str, why: impl Into<String>, fix: &str) -> Failure {
    Failure {
        code: code.into(),
        message: message.into(),
        why: why.into(),
        fix: fix.into(),
    }
}

impl Player {
    pub(super) fn find(system: System, folders: &[PathBuf]) -> Result<Self, Failure> {
        let known = system.players().iter();
        let found = known.filter_map(|(name, before)| {
            Some(Found {
                name,
                program: in_folders(folders, name)?,
                before,
            })
        });
        let found: Vec<_> = found.collect();
        if found.is_empty() {
            let names: Vec<_> = system.players().iter().map(|(name, _)| *name).collect();
            return Err(failure(
                "sound.no_player",
                "nothing here can play a sound",
                format!("murmur looked for {}", names.join(", ")),
                "install one of them, for example the package pipewire or alsa-utils",
            ));
        }
        Ok(Self {
            system,
            found,
            folders: folders.to_vec(),
        })
    }

    pub(super) fn name(&self) -> &'static str {
        self.found[0].name
    }

    /// Asks the system for its own volume. What it does not say is no reason for silence.
    pub(super) fn is_heard(&self) -> Result<(), Failure> {
        let ask = |name: &str, arguments: &[&str]| {
            let mut command = Command::new(in_folders(&self.folders, name)?);
            command.args(arguments).env("LC_ALL", "C");
            run(command, ANSWERS).ok()
        };
        let (is_muted, is_missing) = match self.system {
            System::Linux => {
                let sink = ask("pactl", &["get-default-sink"]).unwrap_or_default();
                let wire = ask("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]);
                let pulse = || ask("pactl", &["get-sink-mute", "@DEFAULT_SINK@"]);
                let said = wire.or_else(pulse).unwrap_or_default();
                // PulseAudio has this one if there is no other.
                (is_mute(&said), sink.trim() == "auto_null")
            }
            System::Mac => {
                let script = "output muted of (get volume settings)";
                let said = ask("osascript", &["-e", script]).unwrap_or_default();
                (said.trim() == "true", false)
            }
            // Windows tells it only to programs that ask in another way.
            System::Windows => (false, false),
        };
        if is_missing {
            return Err(failure(
                "sound.no_output",
                "this computer has no output for sound",
                "the sound system has only an empty output",
                "connect speakers or headphones; until then another machine plays",
            ));
        }
        match is_muted {
            false => Ok(()),
            true => Err(failure(
                "sound.muted",
                "the sound of this computer is off",
                "its volume is 0, or it is muted",
                "turn the sound of the computer on; until then another machine plays",
            )),
        }
    }

    /// The first one that can. Another one is tried if its sound system does not run.
    pub(super) fn play(&self, wav: &[u8]) -> Result<(), Failure> {
        let failed = |why: String| {
            let fix = "run `murmur doctor`, and play another sound on this computer";
            failure("sound.failed", "the sound did not play", why, fix)
        };
        let file = write(wav).map_err(|error| failed(error.to_string()))?;
        let mut why = String::new();
        for found in &self.found {
            let mut command = Command::new(&found.program);
            command.args(found.before);
            match self.system {
                System::Windows => command.env("MURMUR_SOUND", file.path()),
                _ => command.arg(file.path()),
            };
            match run(command, PLAYS) {
                Ok(_) => return Ok(()),
                Err(error) => why = format!("{}: {error}", found.name),
            }
        }
        Err(failed(why))
    }
}

/// Only this account can read it, and it goes when it is dropped.
fn write(wav: &[u8]) -> std::io::Result<tempfile::NamedTempFile> {
    let mut file = tempfile::Builder::new()
        .prefix("murmur-")
        .suffix(".wav")
        .tempfile()?;
    file.write_all(wav)?;
    file.flush()?;
    Ok(file)
}

fn is_mute(said: &str) -> bool {
    let said = said.trim();
    // "Volume: 0.40 [MUTED]" by PipeWire, "Mute: yes" by PulseAudio.
    said.ends_with("[MUTED]") || said == "Volume: 0.00" || said == "Mute: yes"
}

/// Runs it to its end, or ends it. Returns what it wrote.
fn run(mut command: Command, limit: Duration) -> Result<String, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    let started = Instant::now();
    let mut process = command.spawn().map_err(|error| error.to_string())?;
    let status = loop {
        match process.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < limit => std::thread::sleep(LOOK),
            _ => {
                let _ = process.kill();
                let _ = process.wait();
                return Err("it did not end".into());
            }
        }
    };
    // All of these write a line at most, which fits in the pipe.
    let mut said = Vec::new();
    if let Some(mut output) = process.stdout.take() {
        let _ = output.by_ref().take(4_096).read_to_end(&mut said);
    }
    match status.success() {
        true => Ok(String::from_utf8_lossy(&said).into_owned()),
        false => Err(status.to_string()),
    }
}

#[cfg(all(test, unix))]
#[path = "player_tests.rs"]
mod tests;
