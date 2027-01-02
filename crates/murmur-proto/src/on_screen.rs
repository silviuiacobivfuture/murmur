//! What murmur shows on the screen of a machine by itself, and where: its own boxes for
//! notifications, and the card with the progress of files.

use serde::{Deserialize, Serialize};

use crate::Failure;

/// The largest distance from the edge of the screen, in points.
pub const MAX_EDGE: u16 = 400;

/// Who draws the notifications.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoxStyle {
    /// The desktop, in its own way and at its own place.
    #[default]
    System,
    /// murmur, at the place that the Human chose.
    Murmur,
}

impl BoxStyle {
    pub const ALL: [Self; 2] = [Self::System, Self::Murmur];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Murmur => "murmur",
        }
    }

    /// What it means, as the screens say it.
    pub fn about(self) -> &'static str {
        match self {
            Self::System => {
                "Your desktop shows the notifications, in its own look and at its own place."
            }
            Self::Murmur => {
                "murmur shows its own boxes, at the place that you choose below. The types and \
                 the buttons stay the same."
            }
        }
    }
}

/// The nine places on a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spot {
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

impl Spot {
    /// Row by row, as on a screen.
    pub const ALL: [Self; 9] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Left,
        Self::Middle,
        Self::Right,
        Self::BottomLeft,
        Self::Bottom,
        Self::BottomRight,
    ];

    /// As commands have it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::Top => "top",
            Self::TopRight => "top-right",
            Self::Left => "left",
            Self::Middle => "middle",
            Self::Right => "right",
            Self::BottomLeft => "bottom-left",
            Self::Bottom => "bottom",
            Self::BottomRight => "bottom-right",
        }
    }

    /// For people.
    pub fn title(self) -> &'static str {
        match self {
            Self::TopLeft => "Top left",
            Self::Top => "Top",
            Self::TopRight => "Top right",
            Self::Left => "Left",
            Self::Middle => "Middle",
            Self::Right => "Right",
            Self::BottomLeft => "Bottom left",
            Self::Bottom => "Bottom",
            Self::BottomRight => "Bottom right",
        }
    }

    /// Column and row, each 0, 1 or 2.
    pub fn cell(self) -> (u8, u8) {
        let at = Self::ALL.iter().position(|one| *one == self).unwrap_or(0) as u8;
        (at % 3, at / 3)
    }
}

/// Which screen, if the machine has several.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnMonitor {
    /// The one that the Human works on.
    #[default]
    Pointer,
    Main,
}

/// What has a place of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenPart {
    Boxes,
    Progress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScreenPlace {
    pub spot: Spot,
    #[serde(default)]
    pub monitor: OnMonitor,
    /// The distance from the edge of the screen, in points.
    #[serde(default = "edge")]
    pub edge: u16,
}

fn edge() -> u16 {
    24
}

impl ScreenPlace {
    fn at(spot: Spot) -> Self {
        Self {
            spot,
            monitor: OnMonitor::default(),
            edge: edge(),
        }
    }
}

/// Of one machine. Its program keeps them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenSettings {
    pub style: BoxStyle,
    /// Whether the card with the progress of files appears.
    pub progress: bool,
    /// Whether the paste key also pastes, where the cursor is. Else it fills the clipboard.
    #[serde(skip_serializing_if = "is_true")]
    pub paste: bool,
    /// Whether a key of murmur works on the machine that a stream of Moonlight shows.
    #[serde(skip_serializing_if = "is_true")]
    pub streams: bool,
    pub boxes: ScreenPlace,
    pub files: ScreenPlace,
}

fn is_true(value: &bool) -> bool {
    *value
}

impl Default for ScreenSettings {
    fn default() -> Self {
        Self {
            style: BoxStyle::default(),
            progress: true,
            paste: true,
            streams: true,
            boxes: ScreenPlace::at(Spot::TopRight),
            files: ScreenPlace::at(Spot::BottomRight),
        }
    }
}

impl ScreenSettings {
    pub fn place(&self, part: ScreenPart) -> ScreenPlace {
        match part {
            ScreenPart::Boxes => self.boxes,
            ScreenPart::Progress => self.files,
        }
    }

    pub fn change(&mut self, change: ScreenChange) {
        match change {
            ScreenChange::Style { style } => self.style = style,
            ScreenChange::Progress { on } => self.progress = on,
            ScreenChange::Paste { on } => self.paste = on,
            ScreenChange::Streams { on } => self.streams = on,
            ScreenChange::Place { part, place } => {
                let place = ScreenPlace {
                    edge: place.edge.min(MAX_EDGE),
                    ..place
                };
                match part {
                    ScreenPart::Boxes => self.boxes = place,
                    ScreenPart::Progress => self.files = place,
                }
            }
            ScreenChange::Reset => {
                let first = Self::default();
                (self.boxes, self.files) = (first.boxes, first.files);
            }
        }
    }
}

/// `LocalAsk::Screen`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "set", rename_all = "snake_case")]
pub enum ScreenChange {
    Style {
        style: BoxStyle,
    },
    Progress {
        on: bool,
    },
    Paste {
        on: bool,
    },
    Streams {
        on: bool,
    },
    Place {
        part: ScreenPart,
        place: ScreenPlace,
    },
    /// Both places go back to the first ones.
    Reset,
}

/// In `LocalPlace`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalScreen {
    pub settings: ScreenSettings,
    /// Why this desktop cannot show cards of murmur. The notifications of the system take
    /// their place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<Failure>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_touches_only_its_own_setting() {
        let mut now = ScreenSettings::default();
        let place = ScreenPlace {
            spot: Spot::Left,
            monitor: OnMonitor::Main,
            edge: 9_999,
        };
        let part = ScreenPart::Progress;
        now.change(ScreenChange::Place { part, place });
        assert_eq!(now.files.spot, Spot::Left);
        assert_eq!(now.files.edge, MAX_EDGE);
        assert_eq!(now.boxes, ScreenSettings::default().boxes);
        now.change(ScreenChange::Progress { on: false });
        now.change(ScreenChange::Paste { on: false });
        now.change(ScreenChange::Reset);
        assert!(!now.paste);
        assert!(!now.progress);
        assert_eq!(now.files, ScreenSettings::default().files);
    }

    #[test]
    fn settings_of_an_older_or_newer_program_are_read() {
        let old: ScreenSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old, ScreenSettings::default());
        let some = r#"{"boxes":{"spot":"top"},"later":1}"#;
        let some: ScreenSettings = serde_json::from_str(some).unwrap();
        assert_eq!((some.boxes.spot, some.boxes.edge), (Spot::Top, 24));
    }

    #[test]
    fn each_spot_has_its_cell() {
        assert_eq!(Spot::TopLeft.cell(), (0, 0));
        assert_eq!(Spot::Middle.cell(), (1, 1));
        assert_eq!(Spot::BottomRight.cell(), (2, 2));
    }
}
