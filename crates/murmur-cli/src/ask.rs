//! The terminal that questions are asked on. Questions go to standard
//! error so that standard output holds only results.

mod env;

use std::{
    fs::{File, OpenOptions},
    io::{self, BufRead, Write},
    time::Duration,
};

use crossterm::{
    event::{Event, KeyCode, KeyEventKind, KeyModifiers, poll, read},
    terminal::{disable_raw_mode, enable_raw_mode, size},
};

use crate::{
    interrupt::Interrupt,
    prompt::{Input, Screen},
    text::for_console,
};

const MAX_PASSWORD: usize = 1024;

/// A person who can answer. `None` means they interrupted or closed the input.
pub trait Ask: Send {
    fn line(&mut self, prompt: &str) -> io::Result<Option<String>>;
    /// Must not show what is typed.
    fn secret(&mut self, prompt: &str) -> io::Result<Option<String>>;
    /// For questions that are drawn. `None` if only whole lines can be read.
    fn screen(&mut self) -> Option<Box<dyn Screen>> {
        None
    }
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

    fn screen(&mut self) -> Option<Box<dyn Screen>> {
        Drawn::on(Self::open().ok()?)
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

    fn screen(&mut self) -> Option<Box<dyn Screen>> {
        Drawn::on(io::stderr())
    }
}

/// A terminal in raw mode, until it is dropped.
struct Drawn<W: Write> {
    out: W,
    signal: Interrupt,
    _raw: RawMode,
}

impl<W: Write + Send + 'static> Drawn<W> {
    fn on(out: W) -> Option<Box<dyn Screen>> {
        let signal = Interrupt::watch().ok()?;
        let raw = RawMode::enter().ok()?;
        Some(Box::new(Self {
            out,
            signal,
            _raw: raw,
        }))
    }
}

impl<W: Write + Send> Screen for Drawn<W> {
    fn write(&mut self, text: &str) -> io::Result<()> {
        self.out
            .write_all(for_console(text.to_owned()).as_bytes())?;
        self.out.flush()
    }

    fn read(&mut self) -> io::Result<Option<Input>> {
        loop {
            if self.signal.is_received() {
                return Ok(None);
            }
            if !poll(Duration::from_millis(100))? {
                continue;
            }
            match read()? {
                // Windows also reports releases.
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    return Ok(Some(Input::Key(key)));
                }
                Event::Resize(..) => return Ok(Some(Input::Resize)),
                _ => {}
            }
        }
    }

    fn size(&self) -> (usize, usize) {
        match size() {
            Ok((columns, lines)) if columns > 0 => (columns.into(), lines.into()),
            _ => (80, 24),
        }
    }
}

impl<W: Write> Drop for Drawn<W> {
    fn drop(&mut self) {
        // It is hidden while a question is drawn that ended with an error.
        let _ = self.out.write_all(b"\x1b[?25h");
        let _ = self.out.flush();
    }
}

/// Reads a line that is shown only as stars. The terminal is the input.
fn read_secret(out: &mut impl Write, prompt: &str) -> io::Result<Option<String>> {
    // Raw mode first, so that typing ahead is never echoed.
    let signal = Interrupt::watch()?;
    let raw = RawMode::enter()?;
    write!(out, "{prompt}")?;
    out.flush()?;
    let mut password = String::new();
    let entered = loop {
        if signal.is_received() {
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
