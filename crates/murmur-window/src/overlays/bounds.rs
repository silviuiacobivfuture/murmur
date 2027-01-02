//! Sets the limits at one place: for an agent, for the room or for all rooms.

use eframe::egui::{Key, Ui};
use murmur_core::Address;
use murmur_proto::{LimitAsk, LimitKind, LimitOf, Request, WorkLimits};

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    kit::{self, Checked, Refused},
    views::limits::NOTE,
};

pub struct Bounds {
    of: LimitOf<Address>,
    before: WorkLimits,
    typed: Vec<(LimitKind, String)>,
    focused: bool,
}

/// Empty: not set here. "off": no limit, whatever is set further away.
fn read(typed: &str, kind: LimitKind) -> Result<Option<u32>, Refused> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Ok(None);
    }
    if typed.eq_ignore_ascii_case("off") {
        return Ok(Some(0));
    }
    let is_number = typed.bytes().all(|byte| byte.is_ascii_digit());
    let count = typed.parse().ok().filter(|_| is_number);
    match count.filter(|count| (1..=kind.most()).contains(count)) {
        Some(count) => Ok(Some(count)),
        None => Err(Refused {
            what: format!("Write a number from 1 to {}, or off", kind.most()),
            why: "Empty means that it is not set here.".into(),
            instead: None,
        }),
    }
}

fn about(of: &LimitOf<Address>) -> &'static str {
    match of {
        LimitOf::All => "It counts in every room, unless the room or the agent has its own.",
        LimitOf::Room => "It counts unless an agent has its own. Write off for no limit here.",
        LimitOf::Agent(_) => "It counts before what the room says. Write off for no limit.",
    }
}

impl Bounds {
    pub fn new(before: WorkLimits, of: LimitOf<Address>) -> Self {
        let for_agent = matches!(of, LimitOf::Agent(_));
        let kinds = LimitKind::ALL.into_iter();
        let kinds = kinds.filter(|kind| !for_agent || *kind != LimitKind::AtOnce);
        let typed = kinds.map(|kind| {
            let now = match before.get(kind) {
                None => String::new(),
                Some(0) => "off".into(),
                Some(most) => most.to_string(),
            };
            (kind, now)
        });
        Self {
            typed: typed.collect(),
            of,
            before,
            focused: false,
        }
    }

    /// `None` if something cannot be used.
    fn read(&self) -> Option<WorkLimits> {
        let mut limits = WorkLimits::default();
        for (kind, typed) in &self.typed {
            limits.set(*kind, read(typed, *kind).ok()?);
        }
        Some(limits)
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let whose = self.of.words();
        if super::title(ui, &format!("Limits for {whose}")) {
            return Next::Close;
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        let tallest = ui.ctx().content_rect().height() * 0.6;
        eframe::egui::ScrollArea::vertical()
            .max_height(tallest)
            .show(ui, |ui| {
                kit::note(ui, NOTE);
                for (index, (kind, typed)) in self.typed.iter_mut().enumerate() {
                    let wrong = read(typed, *kind).err();
                    let field = Checked::new(("limit for work", kind.word()), kind.title())
                        .hint("Not set here")
                        .help(Some(kind.about()))
                        .refused(wrong.as_ref())
                        .show(ui, typed);
                    if index == 0 {
                        focus_once(&mut self.focused, &field);
                    }
                }
                kit::note(ui, about(&self.of));
            });
        let limits = self.read();
        let reason = match limits {
            None => Some("One of the numbers cannot be used"),
            Some(limits) if limits == self.before => Some("Nothing is different"),
            Some(_) => None,
        };
        let blocked = app.model.blocked().or(reason);
        let (pressed, next) = super::buttons(ui, "Save", blocked);
        if (pressed || enter)
            && next == Next::Stay
            && blocked.is_none()
            && let Some(limits) = limits
        {
            let ask = LimitAsk::Set {
                of: self.of.clone(),
                limits,
            };
            let done = match limits.is_empty() {
                true => format!("Nothing is limited for {whose}"),
                false => format!("Limits for {whose} are set"),
            };
            let action = Action::Limiting {
                ask: ask.clone(),
                done,
                failed: "The limits are unchanged".into(),
            };
            app.act(action, Request::Limits(ask));
            return Next::Close;
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_off_and_nothing_are_three_things() {
        let minutes = LimitKind::Minutes;
        for (typed, expected) in [
            ("", None),
            (" off ", Some(0)),
            ("OFF", Some(0)),
            ("60", Some(60)),
        ] {
            assert_eq!(read(typed, minutes).ok(), Some(expected), "{typed}");
        }
        for typed in ["0", "-1", "+5", "1.5", "soon", "10081", "99999999999"] {
            assert!(read(typed, minutes).is_err(), "{typed}");
        }
        assert!(read("101", LimitKind::Week).is_err());
    }

    #[test]
    fn what_is_set_is_shown_and_read_again() {
        let before = WorkLimits {
            minutes: Some(60),
            week: Some(0),
            ..WorkLimits::default()
        };
        let sheet = Bounds::new(before, LimitOf::Room);
        assert_eq!(sheet.read(), Some(before));
        let agent = LimitOf::Agent("api@desk".parse().unwrap());
        let sheet = Bounds::new(before, agent);
        assert!(
            sheet
                .typed
                .iter()
                .all(|(kind, _)| *kind != LimitKind::AtOnce)
        );
    }

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../murmur-web/page/limits/limits.js");
        for of in [
            LimitOf::All,
            LimitOf::Room,
            LimitOf::Agent("api@desk".parse().unwrap()),
        ] {
            assert!(page.contains(about(&of)), "{}", about(&of));
        }
        for words in [
            "Not set here",
            "Empty means that it is not set here.",
            "One of the numbers cannot be used",
            "Nothing is different",
            "The limits are unchanged",
        ] {
            assert!(page.contains(words), "{words}");
        }
    }
}
