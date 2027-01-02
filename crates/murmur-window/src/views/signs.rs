//! The sign of each kind of request: an icon and a small picture with it, so that the
//! Human knows what is asked before they read it. The page has the same in `signs.js`.

use eframe::egui::{Align2, Color32, CornerRadius, Sense, Ui, Vec2};
use murmur_proto::{Ask, Change, Event, Risk, TaskInfo, TaskWish, Waiting};

use crate::{
    icons,
    theme::{self, Palette, Tone},
};

/// The side of the picture.
pub const SIDE: f32 = 36.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// Claude itself stands still until it is answered.
    Claude,
    Question,
    Command,
    File,
    Web,
    Tool,
    Message,
    Change,
    Money,
    PrivateData,
    Access,
    NoWayBack,
    Allow,
    Finish,
    Refused,
    Lead,
    Versions,
    Text,
    /// Somebody asks for an agent, or to come into a room.
    Person,
}

impl Sign {
    #[cfg(test)]
    const ALL: [Self; 19] = [
        Self::Claude,
        Self::Question,
        Self::Command,
        Self::File,
        Self::Web,
        Self::Tool,
        Self::Message,
        Self::Change,
        Self::Money,
        Self::PrivateData,
        Self::Access,
        Self::NoWayBack,
        Self::Allow,
        Self::Finish,
        Self::Refused,
        Self::Lead,
        Self::Versions,
        Self::Text,
        Self::Person,
    ];

    pub fn of(waiting: &Waiting) -> Self {
        match waiting {
            Waiting::Approval { .. } | Waiting::Answer { .. } => Self::Message,
            Waiting::Question { .. } => Self::Question,
            Waiting::Dialog { item } => match &item.event {
                Event::Dialog(dialog) => Self::of_dialog(&dialog.ask),
                _ => Self::Claude,
            },
            Waiting::Change { change } => Self::of_change(change.change.as_ref()),
            Waiting::Limit { .. } | Waiting::Rule { .. } => Self::Change,
            Waiting::Task { task, wish } => Self::of_task(task, *wish),
            Waiting::Leaderless { .. } => Self::Lead,
            // Nothing asks for a role of a machine any more.
            Waiting::Versions { .. } | Waiting::Update { .. } | Waiting::Role { .. } => {
                Self::Versions
            }
            Waiting::Context { .. } => Self::Text,
            Waiting::Wish { .. } | Waiting::Knock { .. } | Waiting::NetAnswer { .. } => {
                Self::Person
            }
        }
    }

    pub fn of_dialog(ask: &Ask) -> Self {
        match ask {
            Ask::Questions(_) => Self::Claude,
            Ask::Permission(permission) => match permission.tool.as_str() {
                "Bash" => Self::Command,
                "Write" | "Edit" => Self::File,
                "WebFetch" | "WebSearch" => Self::Web,
                _ => Self::Tool,
            },
        }
    }

    pub fn of_change<A, M>(change: Option<&Change<A, M>>) -> Self {
        match change {
            Some(Change::Run { .. }) => Self::Command,
            _ => Self::Change,
        }
    }

    /// What can go wrong says more than that it waits.
    pub fn of_task(task: &TaskInfo, wish: TaskWish) -> Self {
        match (wish, task.place.careful) {
            (TaskWish::Refused, _) => Self::Refused,
            (_, Some(Risk::Money)) => Self::Money,
            (_, Some(Risk::PrivateData)) => Self::PrivateData,
            (_, Some(Risk::Access)) => Self::Access,
            (_, Some(Risk::NoWayBack)) => Self::NoWayBack,
            (TaskWish::Allow, _) => Self::Allow,
            (TaskWish::Finish, _) => Self::Finish,
        }
    }

    pub fn look(self) -> (&'static str, Tone) {
        match self {
            Self::Claude => (icons::ROBOT, Tone::Agent),
            Self::Question => (icons::CHAT_TEXT, Tone::Agent),
            Self::Command => (icons::TERMINAL_WINDOW, Tone::Warn),
            Self::File => (icons::PENCIL_SIMPLE, Tone::Warn),
            Self::Web => (icons::GLOBE, Tone::Warn),
            Self::Tool => (icons::WRENCH, Tone::Warn),
            Self::Message => (icons::PAPER_PLANE_RIGHT, Tone::Accent),
            Self::Change => (icons::HAND_PALM, Tone::Warn),
            Self::Money => (icons::COINS, Tone::Bad),
            Self::PrivateData => (icons::EYE, Tone::Bad),
            Self::Access => (icons::KEY, Tone::Bad),
            Self::NoWayBack => (icons::WARNING, Tone::Bad),
            Self::Allow => (icons::SHIELD_CHECK, Tone::Warn),
            Self::Finish => (icons::CHECK_SQUARE, Tone::Good),
            Self::Refused => (icons::X_CIRCLE, Tone::Bad),
            Self::Lead => (icons::CROWN, Tone::Warn),
            Self::Versions => (icons::ARROWS_CLOCKWISE, Tone::Accent),
            Self::Text => (icons::CLIPBOARD_TEXT, Tone::Accent),
            Self::Person => (icons::USER, Tone::Guest),
        }
    }

    pub fn show(self, ui: &mut Ui) {
        let (glyph, tone) = self.look();
        let color = Palette::of(ui).tone(tone);
        picture(ui, glyph, color);
    }
}

/// An icon on a field in its colour. The words beside it say the same.
pub fn picture(ui: &mut Ui, glyph: &str, color: Color32) {
    /// How much of the colour the field has. As in the page's `.sign`.
    const SHARE: f32 = 0.14;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(SIDE), Sense::hover());
    let field = Palette::of(ui).page.lerp_to_gamma(color, SHARE);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), field);
    let (middle, font) = (Align2::CENTER_CENTER, theme::icon(theme::ICON_CARD));
    painter.text(rect.center(), middle, glyph, font, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn each_kind_has_a_sign_of_its_own() {
        let all: BTreeSet<_> = Sign::ALL.iter().map(|sign| sign.look().0).collect();
        assert_eq!(all.len(), Sign::ALL.len());
    }

    #[test]
    fn the_page_has_the_same_signs() {
        let page = include_str!("../../../murmur-web/page/signs.js");
        let icons = include_str!("../../../murmur-web/page/icons.js");
        for (sign, name) in Sign::ALL.into_iter().zip([
            ("claude", "ROBOT"),
            ("question", "CHAT_TEXT"),
            ("command", "TERMINAL_WINDOW"),
            ("file", "PENCIL_SIMPLE"),
            ("web", "GLOBE"),
            ("tool", "WRENCH"),
            ("message", "PAPER_PLANE_RIGHT"),
            ("change", "HAND_PALM"),
            ("money", "COINS"),
            ("private_data", "EYE"),
            ("access", "KEY"),
            ("no_way_back", "WARNING"),
            ("allow", "SHIELD_CHECK"),
            ("finish", "CHECK_SQUARE"),
            ("refused", "X_CIRCLE"),
            ("lead", "CROWN"),
            ("versions", "ARROWS_CLOCKWISE"),
            ("text", "CLIPBOARD_TEXT"),
            ("person", "USER"),
        ]) {
            let tone = format!("{:?}", sign.look().1).to_lowercase();
            let line = format!("{}: ['{}', '{tone}']", name.0, name.1);
            assert!(page.contains(&line), "{line}");
            assert!(icons.contains(&format!("  {}: '", name.1)), "{}", name.1);
        }
    }
}
