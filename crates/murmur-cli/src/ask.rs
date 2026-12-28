//! Questions, and the terminal they are asked on. Questions go to standard
//! error so that standard output holds only results.

#[cfg(unix)]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{
    fs::{File, OpenOptions},
    io::{self, BufRead, Read, Write},
    time::Duration,
};

use crossterm::{
    event::{Event, KeyCode, KeyEventKind, KeyModifiers, poll, read},
    terminal::{disable_raw_mode, enable_raw_mode},
};
use murmur_proto::Secret;

use crate::{CliError, Env};

const MAX_PASSWORD: usize = 1024;
/// Bounds memory. The daemon has its own, lower limit for messages.
const MAX_INPUT: u64 = 8 * 1024 * 1024;
const TRIES: usize = 3;

/// A person who can answer. `None` means they interrupted or closed the input.
pub trait Ask: Send {
    fn line(&mut self, prompt: &str) -> io::Result<Option<String>>;
    /// Must not show what is typed.
    fn secret(&mut self, prompt: &str) -> io::Result<Option<String>>;
}

pub struct Terminal;

/// The terminal the process belongs to, even when its input and output are
/// redirected. Used only for the PIN, which must be typed by a person.
pub struct ControllingTerminal;

impl ControllingTerminal {
    pub fn exists() -> bool {
        Self::open().is_ok()
    }

    fn open() -> io::Result<File> {
        let name = if cfg!(windows) { "CONOUT$" } else { "/dev/tty" };
        OpenOptions::new().read(true).write(true).open(name)
    }
}

impl Ask for ControllingTerminal {
    fn line(&mut self, _: &str) -> io::Result<Option<String>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn secret(&mut self, prompt: &str) -> io::Result<Option<String>> {
        read_secret(&mut Self::open()?, prompt)
    }
}

/// Restores the terminal on every way out, including errors.
pub struct RawMode(());

impl RawMode {
    pub fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        Ok(Self(()))
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
    }
}

impl Ask for Terminal {
    fn line(&mut self, prompt: &str) -> io::Result<Option<String>> {
        let mut err = io::stderr();
        write!(err, "{prompt}")?;
        err.flush()?;
        let mut line = String::new();
        if io::stdin().lock().read_line(&mut line)? == 0 {
            writeln!(err)?;
            return Ok(None);
        }
        Ok(Some(line.trim().to_owned()))
    }

    fn secret(&mut self, prompt: &str) -> io::Result<Option<String>> {
        read_secret(&mut io::stderr(), prompt)
    }
}

/// Notices that the system asks the program to end while the terminal is raw,
/// when ending at once would leave it unusable.
struct EndSignal {
    #[cfg(unix)]
    received: Arc<AtomicBool>,
    #[cfg(unix)]
    end_at_once: Arc<AtomicBool>,
}

impl EndSignal {
    #[cfg(unix)]
    fn watch() -> io::Result<Self> {
        use signal_hook::{
            consts::{SIGHUP, SIGTERM},
            flag,
        };
        let watch = Self {
            received: Arc::default(),
            end_at_once: Arc::default(),
        };
        for signal in [SIGTERM, SIGHUP] {
            // Handlers stay installed, so afterwards this one ends the program.
            flag::register_conditional_default(signal, Arc::clone(&watch.end_at_once))?;
            flag::register(signal, Arc::clone(&watch.received))?;
        }
        Ok(watch)
    }

    #[cfg(not(unix))]
    fn watch() -> io::Result<Self> {
        Ok(Self {})
    }

    fn received(&self) -> bool {
        #[cfg(unix)]
        return self.received.load(Ordering::Relaxed);
        #[cfg(not(unix))]
        false
    }
}

#[cfg(unix)]
impl Drop for EndSignal {
    fn drop(&mut self) {
        self.end_at_once.store(true, Ordering::Relaxed);
    }
}

/// Reads a line that is shown only as stars. The terminal is the input.
fn read_secret(out: &mut impl Write, prompt: &str) -> io::Result<Option<String>> {
    // Raw mode first, so that typing ahead is never echoed.
    let signal = EndSignal::watch()?;
    let raw = RawMode::enter()?;
    write!(out, "{prompt}")?;
    out.flush()?;
    let mut password = String::new();
    let entered = loop {
        if signal.received() {
            break false;
        }
        if !poll(Duration::from_millis(100))? {
            continue;
        }
        let Event::Key(key) = read()? else { continue };
        // Windows also reports releases.
        if key.kind == KeyEventKind::Release {
            continue;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('c') if control => break false,
            KeyCode::Char('d') if control && password.is_empty() => break false,
            KeyCode::Char('u') if control => {
                write!(out, "{}", "\x08 \x08".repeat(password.chars().count()))?;
                password.clear();
            }
            // A terminal sends Ctrl+J for a pasted line break.
            KeyCode::Enter | KeyCode::Char('j') if control || key.code == KeyCode::Enter => {
                break true;
            }
            KeyCode::Char(c) if !control && password.len() < MAX_PASSWORD => {
                password.push(c);
                write!(out, "*")?;
            }
            KeyCode::Backspace if password.pop().is_some() => write!(out, "\x08 \x08")?,
            _ => {}
        }
        out.flush()?;
    };
    drop(raw);
    writeln!(out)?;
    Ok(entered.then_some(password))
}

fn input(error: io::Error) -> CliError {
    CliError::Input(error.to_string())
}

fn terminal_error(error: io::Error) -> CliError {
    CliError::Terminal(error.to_string())
}

impl Env {
    pub fn can_ask(&self) -> bool {
        self.ask.is_some() && !self.json
    }

    /// Asks for a line, or fails and names the flag to use instead.
    pub fn ask_line(
        &mut self,
        prompt: &str,
        what: &'static str,
        flag: &'static str,
    ) -> Result<String, CliError> {
        match &mut self.ask {
            Some(ask) if !self.json => ask
                .line(prompt)
                .map_err(terminal_error)?
                .ok_or(CliError::Interrupted),
            _ => Err(CliError::NeedsInput { what, flag }),
        }
    }

    /// Asks a yes or no question. An empty answer takes the default.
    pub fn agree(
        &mut self,
        question: &str,
        default: bool,
        flag: &'static str,
    ) -> Result<bool, CliError> {
        let choices = if default { "[Y/n]" } else { "[y/N]" };
        loop {
            let prompt = format!("{question} {choices} ");
            let answer = self.ask_line(&prompt, "your confirmation", flag)?;
            match answer.to_lowercase().as_str() {
                "" => return Ok(default),
                "y" | "yes" => return Ok(true),
                "n" | "no" => return Ok(false),
                _ => self.note("Please answer y or n."),
            }
        }
    }

    /// Stops unless the Human agrees to something that cannot be undone.
    pub fn confirm(&mut self, question: &str, yes: bool) -> Result<(), CliError> {
        if yes || self.agree(question, false, "--yes")? {
            Ok(())
        } else {
            Err(CliError::Declined)
        }
    }

    fn secret(&mut self, prompt: &str) -> Result<String, CliError> {
        match &mut self.ask {
            Some(ask) if !self.json => ask
                .secret(prompt)
                .map_err(terminal_error)?
                .ok_or(CliError::Interrupted),
            _ => Err(CliError::NeedsInput {
                what: "the session password",
                flag: "--password-stdin and pipe it in",
            }),
        }
    }

    /// Asks for the PIN, or returns `None` if nobody can type it. Claude Code
    /// shares its terminal with the commands it runs, so it is never used there.
    pub fn pin(&mut self, prompt: &str) -> Result<Option<Secret>, CliError> {
        let Some(terminal) = &mut self.pin_terminal else {
            return Ok(None);
        };
        if self.json || self.inside_claude {
            return Ok(None);
        }
        let pin = terminal.secret(prompt).map_err(terminal_error)?;
        pin.map(|pin| Some(Secret(pin)))
            .ok_or(CliError::Interrupted)
    }

    /// Reads an existing password.
    pub fn password(&mut self, from_stdin: bool) -> Result<Secret, CliError> {
        let password = if from_stdin {
            self.password_line()?
        } else {
            self.secret("Session password: ")?
        };
        if password.is_empty() {
            return Err(CliError::PasswordMissing);
        }
        Ok(Secret(password))
    }

    /// Reads a new password, twice if it is typed.
    pub fn new_password(&mut self, from_stdin: bool) -> Result<Secret, CliError> {
        if from_stdin {
            return self.password(true);
        }
        for _ in 0..TRIES {
            let password = self.secret("New session password: ")?;
            if password.is_empty() {
                self.note("The password cannot be empty.");
                continue;
            }
            if self.secret("Repeat the password: ")? == password {
                return Ok(Secret(password));
            }
            self.note("The passwords are different. Please try again.");
        }
        Err(CliError::PasswordMismatch)
    }

    fn password_line(&mut self) -> Result<String, CliError> {
        // One byte at a time, so nothing after the first line is taken.
        let mut line = Vec::new();
        let mut byte = [0];
        while self.stdin.read(&mut byte).map_err(input)? == 1 {
            match byte[0] {
                b'\n' => break,
                _ if line.len() >= MAX_PASSWORD => {
                    return Err(CliError::Input("the password is too long".into()));
                }
                byte => line.push(byte),
            }
        }
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        String::from_utf8(line)
            .map_err(|_| CliError::Input("the password is not valid UTF-8 text".into()))
    }

    /// Reads a whole text, telling a person at a terminal how to finish.
    pub fn read_text(&mut self) -> Result<String, CliError> {
        if self.can_ask() {
            let key = if cfg!(windows) {
                "Ctrl+Z and Enter"
            } else {
                "Ctrl+D"
            };
            self.note(&format!(
                "Type the text, then press {key} on an empty line."
            ));
        }
        let mut bytes = Vec::new();
        (&mut self.stdin)
            .take(MAX_INPUT + 1)
            .read_to_end(&mut bytes)
            .map_err(input)?;
        if bytes.len() as u64 > MAX_INPUT {
            return Err(CliError::Input("it is larger than 8 MiB".into()));
        }
        String::from_utf8(bytes).map_err(|_| CliError::Input("it is not valid UTF-8 text".into()))
    }
}
