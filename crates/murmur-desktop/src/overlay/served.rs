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
    is_away: bool,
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
            is_away: false,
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
                if shown && self.is_away {
                    self.screen.take_back();
                }
                let shown = shown && !self.is_away;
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
        let stacks = stacks.filter(|_| !self.is_away);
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

    /// Whether another program fills the screen.
    pub fn away(&mut self, is_away: bool) {
        self.is_away = is_away;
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

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, mpsc::Sender};

    use murmur_proto::{BoxStyle, Spot};

    use super::{
        super::{boxes::tests::card, font::tests::SANS},
        *,
    };

    fn served() -> (Served, Sender<Command>, Arc<Mutex<Vec<Heard>>>) {
        let (told, commands) = channel();
        let said = Arc::<Mutex<Vec<Heard>>>::default();
        let heard = said.clone();
        let say = move |line: &str| {
            heard
                .lock()
                .unwrap()
                .push(serde_json::from_str(line).unwrap());
        };
        let served = Served::with(SANS, commands, Box::new(say)).unwrap();
        (served, told, said)
    }

    fn question() -> Command {
        Command::Box {
            card: card("api wants to write", true),
        }
    }

    #[test]
    fn a_box_is_answered_for_and_a_press_is_passed_on() {
        let (mut served, told, said) = served();
        let now = Instant::now();
        let mut settings = ScreenSettings {
            style: BoxStyle::Murmur,
            ..ScreenSettings::default()
        };
        settings.boxes.spot = Spot::Left;
        told.send(Command::Set { settings }).unwrap();
        told.send(question()).unwrap();
        let layers = served.layers(2.0, now).unwrap();
        assert_eq!(layers.len(), 1);
        let (width, height, pixels) = &layers[0].pixels;
        assert_eq!(pixels.len() as u32, width * height * 4);
        assert_eq!(*said.lock().unwrap(), [Heard::Box { shown: true }]);

        let later = now + Duration::from_secs(1);
        served.press(settings.boxes, (40.0, 12.0), later);
        let last = said.lock().unwrap().last().cloned();
        assert_eq!(last, Some(Heard::Pressed { press: Press::Open }));
    }

    #[test]
    fn over_a_film_the_system_takes_over() {
        let (mut served, told, said) = served();
        let now = Instant::now();
        served.away(true);
        told.send(question()).unwrap();
        assert!(served.layers(1.0, now).unwrap().is_empty());
        assert_eq!(*said.lock().unwrap(), [Heard::Box { shown: false }]);
        served.away(false);
        assert!(served.layers(1.0, now).unwrap().is_empty());
    }

    #[test]
    fn it_ends_by_itself_once_there_is_nothing_to_show() {
        let (mut served, _told, _) = served();
        let now = Instant::now();
        assert!(served.layers(1.0, now).is_some());
        assert!(served.layers(1.0, now + IDLE * 2).is_none());
    }
}
