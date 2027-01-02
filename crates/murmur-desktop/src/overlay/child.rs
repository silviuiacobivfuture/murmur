//! Talks to the murmur that shows the cards on macOS and Windows. It is started when there
//! is something to show.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Child as Process, ChildStdin, Stdio},
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

use murmur_proto::ScreenSettings;

use super::{CardOptions, Command, OnPress, served::Heard};
use crate::DesktopError;

/// Until a box is there, also if the other murmur has to start first.
const PATIENCE: Duration = Duration::from_secs(4);

struct Running {
    process: Process,
    input: ChildStdin,
    boxes: Receiver<bool>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

pub(crate) struct Child {
    options: CardOptions,
    settings: ScreenSettings,
    pressed: OnPress,
    running: Option<Running>,
}

impl Child {
    pub fn start(
        _display: Option<&str>,
        options: &CardOptions,
        pressed: OnPress,
    ) -> Result<Self, DesktopError> {
        Ok(Self {
            options: options.clone(),
            settings: options.settings,
            pressed,
            running: None,
        })
    }

    fn launch(&self) -> Option<Running> {
        let mut command = (self.options.program)().ok()?;
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut process = command.spawn().ok()?;
        let (input, output) = (process.stdin.take()?, process.stdout.take()?);
        let (shown, boxes) = channel();
        let pressed = self.pressed.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                match serde_json::from_str(&line) {
                    Ok(Heard::Box { shown: is_shown }) => {
                        let _ = shown.send(is_shown);
                    }
                    Ok(Heard::Pressed { press }) => pressed(press),
                    Err(_) => {}
                }
            }
        });
        let mut running = Running {
            process,
            input,
            boxes,
        };
        let settings = self.settings;
        write(&mut running.input, &Command::Set { settings }).then_some(running)
    }

    /// Returns whether it was told.
    fn send(&mut self, command: &Command) -> bool {
        if let Some(running) = &mut self.running
            && write(&mut running.input, command)
        {
            return true;
        }
        self.running = None;
        let is_something = match command {
            Command::Box { .. } | Command::Sample => true,
            // A file that is there at once shows nothing.
            Command::Moved { transfer, .. } => transfer.failed || transfer.done < transfer.total,
            _ => false,
        };
        if !is_something {
            return false;
        }
        self.running = self.launch();
        let running = self.running.as_mut();
        running.is_some_and(|running| write(&mut running.input, command))
    }

    pub fn tell(&mut self, command: Command) {
        if let Command::Set { settings } = command {
            self.settings = settings;
        }
        self.send(&command);
    }

    pub fn ask(&mut self, command: Command) -> bool {
        if let Some(running) = &self.running {
            // An answer that came too late belongs to another box.
            while running.boxes.try_recv().is_ok() {}
        }
        if !self.send(&command) {
            return false;
        }
        let running = self.running.as_ref();
        let answer = running.and_then(|running| running.boxes.recv_timeout(PATIENCE).ok());
        if answer.is_none() {
            // Or it would be there twice.
            self.running = None;
        }
        answer.unwrap_or(false)
    }

    /// Neither system tells it. A fullscreen program has a screen of its own there.
    pub fn is_away(&self) -> bool {
        false
    }
}

fn write(input: &mut ChildStdin, command: &Command) -> bool {
    let Ok(line) = serde_json::to_string(command) else {
        return false;
    };
    writeln!(input, "{line}")
        .and_then(|()| input.flush())
        .is_ok()
}
