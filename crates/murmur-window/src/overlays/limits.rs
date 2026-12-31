//! Changes how much this machine keeps.

use eframe::egui::{Key, Ui};
use murmur_proto::{FileLimits, Limits, Request};

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    kit::{self, Button, Field},
    text,
    theme::{self, Tone},
};

const MB: f64 = 1e6;
const GB: f64 = 1e9;

pub struct LimitsEdit {
    old: Old,
    /// What the two fields hold.
    fields: [String; 2],
    focused: bool,
}

#[derive(Clone, Copy)]
enum Old {
    History(Limits),
    Files(FileLimits),
}

impl LimitsEdit {
    pub fn history(old: Limits) -> Self {
        let field = |limit: Option<u32>| limit.map_or(String::new(), |limit| limit.to_string());
        Self {
            old: Old::History(old),
            fields: [field(old.messages), field(old.clips)],
            focused: false,
        }
    }

    pub fn files(old: FileLimits) -> Self {
        let field = |bytes: u64, unit| text::short_number(bytes as f64 / unit);
        Self {
            old: Old::Files(old),
            fields: [field(old.space, GB), field(old.automatic, MB)],
            focused: false,
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, about, labels) = match self.old {
            Old::History(_) => (
                "Change what is kept",
                "This machine deletes older history beyond these numbers. An empty field keeps \
                 all of it.",
                ["Newest messages per agent", "Newest clips"],
            ),
            Old::Files(_) => (
                "Change the limits for files",
                "If the space is full, this machine deletes the oldest files from other \
                 machines. Files larger than the second number come when you ask for them. \
                 0 means all of them.",
                [
                    "Space for files, in GB",
                    "Largest file that comes by itself, in MB",
                ],
            ),
        };
        if super::title(ui, title) {
            return Next::Close;
        }
        kit::note(ui, about);
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        for (index, (label, value)) in labels.into_iter().zip(&mut self.fields).enumerate() {
            kit::text(ui, label, theme::medium(theme::BODY), None);
            let field = Field::new(("limit", index), label).show(ui, value);
            if index == 0 {
                focus_once(&mut self.focused, &field);
            }
        }
        let new = self.read();
        if new.is_none() {
            kit::text(
                ui,
                "Enter numbers",
                theme::regular(theme::SMALL),
                Some(Tone::Warn),
            );
        }
        let less = new.as_ref().is_some_and(|new| new.is_less);
        if less {
            let what = match self.old {
                Old::History(_) => "older history is deleted. It cannot be undone.",
                Old::Files(_) => "older files from other machines are deleted.",
            };
            let warning = format!("This is less than now, so {what}");
            kit::text(ui, warning, theme::regular(theme::SMALL), Some(Tone::Warn));
        }
        ui.add_space(4.0);
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let reason = match &new {
                    None => Some("Enter numbers"),
                    Some(new) if new.is_same => Some("Nothing was changed"),
                    Some(_) => None,
                };
                let blocked = app.model.blocked().or(reason);
                let button = if less {
                    Button::new("Delete older ones").danger()
                } else {
                    Button::new("Change").primary()
                };
                let clicked = ui.add(button.blocked(blocked)).clicked();
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                } else if (clicked || (enter && blocked.is_none() && !less))
                    && let Some(new) = new
                {
                    app.act(Action::Limits, new.request);
                    next = Next::Close;
                }
            });
        });
        next
    }

    /// `None` if a field is not a number.
    fn read(&self) -> Option<New> {
        let [first, second] = &self.fields;
        match self.old {
            Old::History(old) => {
                let limits = Limits {
                    messages: count(first)?,
                    clips: count(second)?,
                    ..old
                };
                let is_less = |new: Option<u32>, old: Option<u32>| {
                    new.is_some_and(|new| old.is_none_or(|old| new < old))
                };
                Some(New {
                    is_less: is_less(limits.messages, old.messages)
                        || is_less(limits.clips, old.clips),
                    is_same: limits == old,
                    request: Request::SetLimits { limits },
                })
            }
            Old::Files(old) => {
                let limits = FileLimits {
                    space: bytes(first, GB)?,
                    automatic: bytes(second, MB)?,
                };
                Some(New {
                    is_less: limits.space < old.space,
                    is_same: limits == old,
                    request: Request::SetFileLimits { limits },
                })
            }
        }
    }
}

struct New {
    is_less: bool,
    is_same: bool,
    request: Request,
}

/// Nothing means no limit. The outer `None` is for what is not a number.
fn count(text: &str) -> Option<Option<u32>> {
    match text.trim() {
        "" => Some(None),
        text => text.parse().ok().map(Some),
    }
}

fn bytes(text: &str, unit: f64) -> Option<u64> {
    let number: f64 = text.trim().replace(',', ".").parse().ok()?;
    let bytes = (number * unit).round();
    // More than a million GB is a slip.
    (0.0..1e15).contains(&bytes).then_some(bytes as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_written_and_everything_else_is_refused() {
        assert_eq!(count(" 12 "), Some(Some(12)));
        assert_eq!(count(""), Some(None));
        assert_eq!(count("-1"), None);
        assert_eq!(bytes("2.5", GB), Some(2_500_000_000));
        assert_eq!(bytes("0,5", MB), Some(500_000));
        assert_eq!(bytes("0", MB), Some(0));
        for bad in ["", "x", "-1", "nan", "inf", "1e30"] {
            assert_eq!(bytes(bad, GB), None, "{bad}");
        }
    }
}
