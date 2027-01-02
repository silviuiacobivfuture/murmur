//! The murmur that shows the cards on macOS and Windows, apart from its window: it reads
//! what to show from the murmur that started it, and tells what was pressed. It ends with
//! that one, and by itself when there was nothing to show for a while.

use std::{
    io::{BufRead, Write},
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

use murmur_proto::{ScreenPlace, ScreenSettings};
use serde::{Deserialize, Serialize};

use super::{
    press::Press,
    screen::{Command, Screen},
};

/// Until the next start costs more than waiting.
const IDLE: Duration = Duration::from_secs(20);

/// One line from the murmur that shows the cards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub(super) enum Heard {
    /// The answer to a box: whether it is there.
    Box {
        shown: bool,
    },
    Pressed {
        press: Press,
    },
}

/// Cards at one place, ready to be put on a screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub place: ScreenPlace,
    /// In points.
    pub size: (f32, f32),
    /// Width, height, and red, green, blue and alpha of each pixel, premultiplied.
    pub pixels: (u32, u32, Vec<u8>),
}

pub struct Served {
    screen: Screen,
    commands: Receiver<Command>,
    say: Box<dyn FnMut(&str) + Send>,
    idle: Option<Instant>,
}

impl Served {
    /// Reads from standard input, and ends this program with it. `None` if `font` is none.
    pub fn start(font: &'static [u8]) -> Option<Self> {
        let (told, commands) = channel();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                let Ok(command) = serde_json::from_str::<Command>(&line) else {
                    continue;
                };
                if told.send(command).is_err() {
                    break;
                }
            }
            // Nothing may stay on the screen without the murmur that it is from.
            std::process::exit(0);
        });
        let say = |line: &str| {
            let mut output = std::io::stdout();
            // If nobody listens, standard input ends too.
            let _ = writeln!(output, "{line}").and_then(|()| output.flush());
        };
        Self::with(font, commands, Box::new(say))
    }

    pub(super) fn with(
        font: &'static [u8],
        commands: Receiver<Command>,
        say: Box<dyn FnMut(&str) + Send>,
    ) -> Option<Self> {
        Some(Self {
            screen: Screen::new(font, ScreenSettings::default())?,
            commands,
            say,
            idle: None,
        })
    }

    fn say(&mut self, heard: &Heard) {
        if let Ok(line) = serde_json::to_string(heard) {
            (self.say)(&line);
        }
    }

    /// What has to be on the screen now. `None` once this program is not needed any more.
    pub fn layers(&mut self, scale: f32, now: Instant) -> Option<Vec<Layer>> {
        while let Ok(command) = self.commands.try_recv() {
            let is_box = matches!(command, Command::Box { .. });
            let (shown, press) = self.screen.take(command, now);
            if is_box {
                self.say(&Heard::Box { shown });
            }
            if let Some(press) = press {
                self.say(&Heard::Pressed { press });
            }
        }
        if self.screen.is_busy(now) {
            self.idle = None;
        } else if now.duration_since(*self.idle.get_or_insert(now)) > IDLE {
            return None;
        }
        let stacks = self.screen.stacks(scale, now).into_iter();
        let layers = stacks.map(|stack| {
            let pixels = &stack.picture.pixels;
            Layer {
                place: stack.place,
                size: stack.picture.size,
                pixels: (pixels.width(), pixels.height(), pixels.data().to_vec()),
            }
        });
        Some(layers.collect())
    }

    /// The pointer is on the cards of a place, or on none.
    pub fn pointer(&mut self, place: Option<ScreenPlace>) {
        self.screen.pointer(place);
    }

    /// In points from the corner of the cards.
    pub fn press(&mut self, place: ScreenPlace, at: (f32, f32), now: Instant) {
        for press in self.screen.press(place, at, now) {
            self.say(&Heard::Pressed { press });
        }
    }
}
