//! What murmur shows on the screen by itself, and where.

use clap::{Subcommand, ValueEnum};
use murmur_proto::{
    BoxStyle, MAX_EDGE, OnMonitor, ScreenChange, ScreenPart, ScreenPlace, ScreenSettings, Spot,
};

use super::{On, Switch};

#[derive(Debug, Clone, Subcommand)]
pub enum OnScreen {
    /// Choose who shows the notifications: your desktop, or murmur in its own boxes
    Style {
        #[arg(value_enum)]
        style: StyleWord,
        #[command(flatten)]
        on: On,
    },
    /// Show a card with the progress of copies, downloads and pastes, or show none
    Progress {
        #[arg(value_enum)]
        switch: Switch,
        #[command(flatten)]
        on: On,
    },
    /// Choose the place of the boxes or of the progress card on the screen
    Place {
        #[arg(value_enum)]
        part: PartWord,
        #[arg(value_enum)]
        spot: SpotWord,
        /// The distance from the edge of the screen, in points
        #[arg(long, value_name = "POINTS",
              value_parser = clap::value_parser!(u16).range(0..=i64::from(MAX_EDGE)))]
        edge: Option<u16>,
        /// With several screens: the one that you work on, or the main one
        #[arg(long, value_enum)]
        screen: Option<MonitorWord>,
        #[command(flatten)]
        on: On,
    },
    /// Show a sample of the boxes and the card at their places, for a few seconds
    Test {
        #[command(flatten)]
        on: On,
    },
    /// Put the boxes and the card back to their first places
    Reset {
        #[command(flatten)]
        on: On,
    },
}

impl OnScreen {
    /// The machine of `--on`.
    pub fn machine(&self) -> Option<String> {
        let (Self::Style { on, .. }
        | Self::Progress { on, .. }
        | Self::Place { on, .. }
        | Self::Test { on }
        | Self::Reset { on }) = self;
        on.on.clone()
    }

    /// What it changes. `None` for the test, which changes nothing.
    pub fn change(&self, now: &ScreenSettings) -> Option<ScreenChange> {
        Some(match self {
            Self::Style { style, .. } => ScreenChange::Style {
                style: match style {
                    StyleWord::System => BoxStyle::System,
                    StyleWord::Murmur => BoxStyle::Murmur,
                },
            },
            Self::Progress { switch, .. } => ScreenChange::Progress {
                on: *switch == Switch::On,
            },
            Self::Place {
                part,
                spot,
                edge,
                screen,
                ..
            } => {
                let part = match part {
                    PartWord::Boxes => ScreenPart::Boxes,
                    PartWord::Progress => ScreenPart::Progress,
                };
                let before = now.place(part);
                let place = ScreenPlace {
                    spot: spot.spot(),
                    monitor: match screen {
                        None => before.monitor,
                        Some(MonitorWord::Pointer) => OnMonitor::Pointer,
                        Some(MonitorWord::Main) => OnMonitor::Main,
                    },
                    edge: edge.unwrap_or(before.edge),
                };
                ScreenChange::Place { part, place }
            }
            Self::Reset { .. } => ScreenChange::Reset,
            Self::Test { .. } => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StyleWord {
    /// Your desktop, in its own look and at its own place
    System,
    /// murmur, at the place that you choose
    Murmur,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PartWord {
    /// murmur's own notification boxes
    Boxes,
    /// The card with the files on their way
    Progress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum MonitorWord {
    /// The one that you work on
    Pointer,
    /// The main one of your desktop
    Main,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SpotWord {
    TopLeft,
    Top,
    TopRight,
    Left,
    Middle,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl SpotWord {
    fn spot(self) -> Spot {
        match self {
            Self::TopLeft => Spot::TopLeft,
            Self::Top => Spot::Top,
            Self::TopRight => Spot::TopRight,
            Self::Left => Spot::Left,
            Self::Middle => Spot::Middle,
            Self::Right => Spot::Right,
            Self::BottomLeft => Spot::BottomLeft,
            Self::Bottom => Spot::Bottom,
            Self::BottomRight => Spot::BottomRight,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_those_of_the_rest_of_murmur() {
        for word in SpotWord::value_variants() {
            let name = word.to_possible_value().unwrap().get_name().to_owned();
            assert_eq!(name, word.spot().as_str());
        }
        assert_eq!(SpotWord::value_variants().len(), Spot::ALL.len());
    }

    #[test]
    fn a_new_place_keeps_what_was_not_named() {
        let mut now = ScreenSettings::default();
        now.files.edge = 60;
        now.files.monitor = OnMonitor::Main;
        let place = OnScreen::Place {
            part: PartWord::Progress,
            spot: SpotWord::Left,
            edge: None,
            screen: None,
            on: On { on: None },
        };
        now.change(place.change(&now).unwrap());
        assert_eq!(now.files.spot, Spot::Left);
        assert_eq!((now.files.edge, now.files.monitor), (60, OnMonitor::Main));
    }
}
