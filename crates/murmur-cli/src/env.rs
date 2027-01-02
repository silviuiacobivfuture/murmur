//! Everything a command touches outside its arguments, so tests can replace it.

use std::{
    env,
    io::{self, ErrorKind, IsTerminal, Read, Write},
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use jiff::tz::TimeZone;
use murmur_core::Label;
use murmur_proto::{Failure, Secret};
use serde::Serialize;

use crate::{
    CliError,
    ask::{Ask, ControllingTerminal, Terminal},
    check::{Host, Hotkeys},
    commands::Extras,
    json,
    look::{Look, Tone},
    service::{Service, System, Tools},
    talk::Talk,
    text::{clean, for_console, indent, reflow},
};

const PORT: u16 = 47800;
pub(crate) const PASSWORD_STDIN: &str = "--password-stdin";

/// The session of the Claude where a command was typed, from the program that runs it there.
/// An agent can set it too, so it only leads to a question.
pub const TYPED_IN: &str = "MURMUR_TYPED_IN";

/// See `Env::program`.
#[derive(Clone, Copy)]
pub struct Program {
    pub extras: fn() -> Extras,
    /// Shows the hotkeys, and asks before it sets them up.
    pub hotkeys: fn(&mut Env) -> Result<(), CliError>,
}

pub struct Env {
    /// The daemon's socket.
    pub socket: PathBuf,
    pub out: Box<dyn Write + Send>,
    pub err: Box<dyn Write + Send>,
    pub stdin: Box<dyn Read + Send>,
    /// `None` when nobody can answer.
    pub ask: Option<Box<dyn Ask>>,
    /// Where the PIN is typed, whatever standard input is.
    pub pin_terminal: Option<Box<dyn Ask>>,
    pub out_color: bool,
    pub err_color: bool,
    /// It knows 256 colours.
    pub shades: bool,
    /// The terminal can move its cursor, so questions and live views can be
    /// drawn. Without it, everything is asked and told in lines.
    pub can_draw: bool,
    /// The terminal's width, or `None` when the output is not a terminal.
    pub width: Option<usize>,
    pub json: bool,
    /// The room that was named, if this machine is in several.
    pub room: Option<String>,
    /// The other machine that the command is for, instead of this one.
    pub on: Option<Label>,
    /// A script writes the murmur password on the first line of standard input.
    pub is_piped: bool,
    /// That line, once it was read.
    pub piped: Option<Secret>,
    /// `--yes`: what another machine warns of is fine.
    pub sure: bool,
    /// Relative paths start here.
    pub folder: PathBuf,
    pub hostname: String,
    /// The process was started by Claude Code rather than typed by a person.
    pub inside_claude: bool,
    /// The Claude session where somebody typed this command after `/murmur`.
    pub typed_in: Option<String>,
    pub zone: TimeZone,
    pub now: fn() -> u64,
    /// Runs system commands.
    pub system: Box<dyn System>,
    pub service: Service,
    pub tailnet: murmur_tailnet::Client,
    pub tailscale: String,
    /// The `claude` command, and whether it has murmur's plugin. The program
    /// finds out, since this crate knows nothing of plugins.
    pub claude: String,
    /// What texts are written in, with its arguments.
    pub editor: String,
    pub has_plugin: bool,
    /// Looks at the hotkeys of this machine, which only the program knows. It is
    /// told whether the daemon runs. `None` where there can be none.
    pub hotkeys: fn(bool) -> Option<Hotkeys>,
    /// The daemon's UDP port and folder.
    pub port: u16,
    pub data: PathBuf,
    pub host: Host,
    /// Whether this is a graphical session of that kind.
    pub x11: bool,
    pub wayland: bool,
    /// What only the program itself can do at the end of setup.
    pub program: Option<Program>,
    /// Setup goes on after this command, which then says what to do next.
    pub more_follows: bool,
    /// The room that this command led to, for what follows.
    pub entered: Option<murmur_proto::Status>,
    /// How long to wait for the daemon after starting it.
    pub start_timeout: Duration,
    /// How long setup waits until a person has brought this machine on its net.
    pub net_patience: Duration,
    /// Where a longer conversation is, such as setup.
    pub talk: Talk,
}

impl Env {
    /// The real terminal, files and system.
    pub fn real() -> Self {
        let set = |name: &str| env::var_os(name).is_some_and(|value| !value.is_empty());
        let can_draw = env::var_os("TERM").is_none_or(|term| term != "dumb") && ansi_works();
        let color = !set("NO_COLOR") && can_draw;
        let out_terminal = io::stdout().is_terminal();
        let err_terminal = io::stderr().is_terminal();
        // Set by programs that show the output elsewhere, such as Claude Code.
        let can_use_terminal = !set("MURMUR_NO_TERMINAL");
        let can_ask = can_use_terminal && io::stdin().is_terminal() && err_terminal;
        let hostname = gethostname::gethostname().to_string_lossy().into_owned();
        let mut options = env::args_os().take_while(|option| option != "--");
        Self {
            socket: murmur_client::default_path(),
            out: Box::new(io::stdout()),
            err: Box::new(io::stderr()),
            stdin: Box::new(io::stdin()),
            ask: can_ask.then(|| Box::new(Terminal) as Box<dyn Ask>),
            pin_terminal: (can_use_terminal && ControllingTerminal::exists())
                .then(|| Box::new(ControllingTerminal) as Box<dyn Ask>),
            out_color: color && out_terminal,
            err_color: color && err_terminal,
            shades: many_colours(),
            can_draw,
            width: out_terminal.then(terminal_width),
            json: false,
            room: None,
            on: None,
            // For the commands that are not of this crate.
            is_piped: options.any(|option| option == PASSWORD_STDIN),
            piped: None,
            sure: false,
            folder: env::current_dir().unwrap_or_default(),
            hostname,
            inside_claude: set("CLAUDECODE"),
            typed_in: env::var(TYPED_IN).ok().filter(|name| !name.is_empty()),
            zone: zone(),
            now: unix_millis,
            system: Box::new(Tools),
            service: Service::current(),
            tailnet: murmur_tailnet::Client::default(),
            tailscale: tailscale_program(),
            claude: "claude".into(),
            editor: crate::editor::program(),
            has_plugin: true,
            hotkeys: |_| None,
            port: PORT,
            data: data_folder(),
            host: host(),
            x11: set("DISPLAY") && !set("WAYLAND_DISPLAY"),
            wayland: set("WAYLAND_DISPLAY"),
            program: None,
            more_follows: false,
            entered: None,
            start_timeout: Duration::from_secs(10),
            // Somebody may have to ask an administrator meanwhile.
            net_patience: Duration::from_secs(10 * 60),
            talk: Talk::default(),
        }
    }

    pub fn look(&self) -> Look {
        Look {
            color: self.out_color,
            shades: self.shades,
            width: self.width,
            now: (self.now)(),
            zone: self.zone.clone(),
        }
    }

    /// As `look`, for standard error.
    pub fn err_look(&self) -> Look {
        Look {
            color: self.err_color,
            ..self.look()
        }
    }

    /// Writes a result to standard output.
    pub fn print(&mut self, text: &str) -> Result<(), CliError> {
        self.talk.rest();
        let mut text = reflow(text.trim_end_matches('\n'), self.width);
        text.push('\n');
        if self.width.is_some() {
            text = for_console(text);
        }
        self.write_raw(text.as_bytes())
    }

    pub fn write_raw(&mut self, bytes: &[u8]) -> Result<(), CliError> {
        self.out
            .write_all(bytes)
            .and_then(|()| self.out.flush())
            .map_err(|error| match error.kind() {
                ErrorKind::BrokenPipe => CliError::OutputClosed,
                _ => CliError::Output(error.to_string()),
            })
    }

    pub fn print_json(&mut self, value: &impl Serialize) -> Result<(), CliError> {
        let text = json::render(value, self.width.is_some())?;
        // Breaking a line inside a string would change it.
        self.write_raw(format!("{text}\n").as_bytes())
    }

    /// Writes progress for a person to standard error.
    pub fn note(&mut self, text: &str) {
        if !self.json {
            self.talk.rest();
            // Losing a progress line must not stop the work itself.
            let look = self.err_look();
            let lines = text.trim_end_matches('\n').split('\n');
            let lines: Vec<_> = lines.map(|l| look.commands(Tone::Plain, l)).collect();
            let mut text = reflow(&lines.join("\n"), self.width);
            if self.ask.is_some() {
                text = for_console(text);
            }
            let _ = writeln!(self.err, "{text}");
            let _ = self.err.flush();
        }
    }

    /// Starts a part of a longer conversation: its title, and what it is about.
    pub fn part(&mut self, title: &str, about: &str) {
        let look = self.err_look();
        self.note(&format!("\n{}{}", look.heading(title), look.hint(about)));
    }

    /// What the Human should know before a yes or no. "+" speaks for yes.
    pub fn weigh(&mut self, pros: &[&str], cons: &[&str], advice: &str) {
        let look = self.err_look();
        self.note(look.weigh(pros, cons, advice).trim_end());
    }

    /// Shows an error that does not stop the command.
    pub fn warn(&mut self, failure: &Failure) {
        let text = self.failure_text(failure);
        self.note(&text);
    }

    pub fn report(&mut self, error: &CliError) {
        if matches!(error, CliError::OutputClosed | CliError::Reported(_)) {
            return;
        }
        let failure = error.failure();
        if self.json {
            // Standard output always holds the one JSON result.
            let _ = self.print_json(&serde_json::json!({ "error": failure }));
        } else {
            self.warn(&failure);
        }
    }

    fn failure_text(&self, failure: &Failure) -> String {
        let look = self.err_look();
        let body = |name: &str, text: &str| {
            let text = indent(&clean(text), 7, self.width);
            format!("  {} {}", look.paint(Tone::Quiet, name), text.trim_start())
        };
        format!(
            "{}: {}\n{}{}",
            look.paint(Tone::Bad, &format!("error[{}]", clean(&failure.code))),
            clean(&failure.message),
            body("why:", &failure.why),
            body("fix:", &failure.fix),
        )
    }

    pub fn absolute(&self, path: &std::path::Path) -> PathBuf {
        // The daemon runs in another folder.
        self.folder.join(path)
    }
}

/// Turns a hostname into a valid machine name.
pub fn machine_name(hostname: &str) -> Option<Label> {
    let first = hostname.split('.').next().unwrap_or_default();
    let mut name = String::new();
    for c in first.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            name.push(c);
        } else if !name.ends_with('-') && matches!(c, '-' | '_' | ' ') {
            name.push('-');
        }
    }
    name.truncate(63);
    name.trim_matches('-').parse().ok()
}

/// Where the daemon keeps its data.
pub fn data_folder() -> PathBuf {
    let home = env::home_dir().unwrap_or_default();
    let var = |name: &str| env::var_os(name).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else if cfg!(windows) {
        var("LOCALAPPDATA").unwrap_or(home)
    } else {
        var("XDG_DATA_HOME")
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"))
    };
    base.join("murmur")
}

fn host() -> Host {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let brew = ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
        .iter()
        .any(|path| std::path::Path::new(path).exists());
    Host::new(env::consts::OS, env::consts::ARCH, &release, brew)
}

/// Read directly, since looking the zone up by its name first goes through the
/// folders of all zones. Only the name is lost, which is never shown.
fn zone() -> TimeZone {
    let local = || {
        let is_plain = cfg!(unix) && env::var_os("TZ").is_none();
        let data = is_plain.then(|| std::fs::read("/etc/localtime"))?.ok()?;
        TimeZone::tzif("Local", &data).ok()
    };
    local().unwrap_or_else(TimeZone::system)
}

fn terminal_width() -> usize {
    match crossterm::terminal::size() {
        Ok((width, _)) if width > 0 => width.into(),
        _ => 80,
    }
}

fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|time| u64::try_from(time.as_millis()).ok())
        .unwrap_or(0)
}

/// Older Windows consoles show escape codes as text unless asked not to.
fn ansi_works() -> bool {
    #[cfg(windows)]
    return crossterm::ansi_support::supports_ansi();
    #[cfg(not(windows))]
    true
}

/// Those that do not know them show other colours or none, so this is only true
/// for terminals that say so.
fn many_colours() -> bool {
    let var = |name: &str| env::var(name).unwrap_or_default();
    let term = var("TERM");
    cfg!(windows)
        || ["256", "direct", "kitty", "ghostty", "alacritty"]
            .iter()
            .any(|name| term.contains(name))
        || !var("COLORTERM").is_empty()
        || var("TERM_PROGRAM") == "Apple_Terminal"
}

fn tailscale_program() -> String {
    let program = murmur_tailnet::Client::default().program();
    program.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_time_zone_is_the_systems() {
        let (here, system) = (zone(), TimeZone::system());
        for month in 0..24 {
            let time = jiff::Timestamp::from_second(1_780_000_000 + month * 2_592_000).unwrap();
            assert_eq!(here.to_offset(time), system.to_offset(time));
        }
    }

    #[test]
    fn hostnames_become_valid_names() {
        let name = |host: &str| machine_name(host).map(String::from);
        assert_eq!(name("Build_Box.local").as_deref(), Some("build-box"));
        assert_eq!(
            name("Ana's MacBook Pro").as_deref(),
            Some("anas-macbook-pro")
        );
        assert_eq!(name("-x-").as_deref(), Some("x"));
        assert_eq!(name(&format!("{}-b", "a".repeat(62))).unwrap().len(), 62);
        for bad in ["", "日本", ".local", "---"] {
            assert_eq!(name(bad), None, "{bad}");
        }
    }
}
