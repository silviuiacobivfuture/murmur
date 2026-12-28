//! The whole screen, and the keys that are pressed on it.

use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use crossterm::{
    cursor,
    event::{Event, KeyCode, KeyEventKind, KeyModifiers, poll, read},
    execute,
    terminal::{Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, size},
};
use tokio::sync::mpsc;

use crate::{ask::RawMode, text::for_console};

/// How soon it is noticed that nobody wants keys any more.
const LOOK_UP: Duration = Duration::from_millis(50);

/// The alternate screen. The normal one returns on every way out.
pub struct Window {
    raw: Option<RawMode>,
}

impl Window {
    pub fn enter() -> io::Result<Self> {
        let window = Self {
            raw: Some(RawMode::enter()?),
        };
        execute!(io::stdout(), EnterAlternateScreen, cursor::Hide)?;
        Ok(window)
    }

    /// Columns and lines.
    pub fn size(&self) -> (usize, usize) {
        match size() {
            Ok((columns, lines)) if columns > 0 => (columns.into(), lines.into()),
            _ => (80, 24),
        }
    }

    pub fn draw(&self, lines: &[String]) -> io::Result<()> {
        let mut frame = String::from("\x1b[H");
        for (index, line) in lines.iter().enumerate() {
            // Clearing after each line, not the whole screen, avoids flicker.
            frame += &format!("{line}\x1b[K");
            if index + 1 < lines.len() {
                frame += "\r\n";
            }
        }
        frame += "\x1b[J";
        let mut out = io::stdout().lock();
        out.write_all(for_console(frame).as_bytes())?;
        out.flush()
    }

    /// Clears the screen for questions, which begin at its top.
    pub fn pause(&mut self) -> io::Result<()> {
        self.raw = None;
        execute!(
            io::stdout(),
            Clear(ClearType::All),
            cursor::MoveTo(0, 0),
            cursor::Show
        )
    }

    pub fn resume(&mut self) -> io::Result<()> {
        self.raw = Some(RawMode::enter()?);
        execute!(io::stdout(), cursor::Hide)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), cursor::Show, LeaveAlternateScreen);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Up,
    Down,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Back,
    Interrupt,
    Char(char),
    Redraw,
}

/// Reads keys until it is dropped. After that, others can read them.
pub struct Keys {
    receiver: mpsc::Receiver<Press>,
    stopped: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Keys {
    pub fn read() -> Self {
        let (sender, receiver) = mpsc::channel(32);
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&stopped);
        let thread = thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let event = match poll(LOOK_UP) {
                    Ok(false) => continue,
                    Ok(true) => read(),
                    Err(error) => Err(error),
                };
                let Ok(event) = event else { return };
                let Some(press) = press(&event) else { continue };
                // The view draws faster than anybody types, so a full channel
                // means that it is gone.
                if sender.try_send(press).is_err() && sender.is_closed() {
                    return;
                }
            }
        });
        Self {
            receiver,
            stopped,
            thread: Some(thread),
        }
    }

    pub async fn next(&mut self) -> Option<Press> {
        self.receiver.recv().await
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn press(event: &Event) -> Option<Press> {
    let key = match event {
        Event::Resize(..) => return Some(Press::Redraw),
        // Windows also reports releases.
        Event::Key(key) if key.kind != KeyEventKind::Release => key,
        _ => return None,
    };
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    Some(match key.code {
        KeyCode::Char('c') if control => Press::Interrupt,
        KeyCode::Char(_) if control => return None,
        KeyCode::Char(c) => Press::Char(c.to_ascii_lowercase()),
        KeyCode::Up | KeyCode::BackTab => Press::Up,
        KeyCode::Down | KeyCode::Tab => Press::Down,
        KeyCode::PageUp => Press::PageUp,
        KeyCode::PageDown => Press::PageDown,
        KeyCode::Home => Press::Home,
        KeyCode::End => Press::End,
        KeyCode::Enter => Press::Enter,
        KeyCode::Right => Press::Right,
        KeyCode::Esc | KeyCode::Left | KeyCode::Backspace => Press::Back,
        _ => return None,
    })
}
