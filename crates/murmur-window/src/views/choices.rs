//! The questions of a dialog, with the answers that can be picked or written.

use eframe::egui::{Id, Label, RichText, Ui};
use murmur_proto::{Choice, DialogReply, EntryId, Pick};
use serde::{Deserialize, Serialize};

use super::cards;
use crate::{
    app::App,
    herdr::look,
    icons,
    kit::{self, Area, Button, Offer},
    text,
    theme::{self, Palette},
};

/// As in murmur-proto, in letters that can take four bytes each.
const MAX_PICK: usize = murmur_proto::MAX_PICK / 4 - 96;

/// An answer to one question that is not sent yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    options: Vec<u8>,
    /// Answered in one's own words, alone or besides the choices.
    own: bool,
    other: String,
    noted: bool,
    notes: String,
}

impl Draft {
    pub fn is_touched(&self) -> bool {
        let is_written = |text: &str| !text.trim().is_empty();
        !self.options.is_empty() || is_written(&self.other) || is_written(&self.notes)
    }

    fn is_answer(&self) -> bool {
        match self.own {
            true => !self.other.trim().is_empty(),
            false => !self.options.is_empty(),
        }
    }

    fn pick(&self) -> Pick {
        let mut options = self.options.clone();
        options.sort_unstable();
        let said = |given: bool, text: &str| match given {
            true => text.trim().to_owned(),
            false => String::new(),
        };
        Pick {
            options,
            other: said(self.own, &self.other),
            notes: said(self.noted, &self.notes),
        }
    }

    fn toggle(&mut self, option: u8, several: bool) {
        if !several {
            (self.options, self.own) = (vec![option], false);
        } else if self.options.contains(&option) {
            self.options.retain(|other| *other != option);
        } else {
            self.options.push(option);
        }
    }

    fn toggle_own(&mut self, several: bool) {
        self.own = !several || !self.own;
        if !several {
            self.options.clear();
        }
    }
}

/// Returns the answer once it is complete and was sent.
pub fn show(
    app: &mut App,
    ui: &mut Ui,
    session: &str,
    dialog: EntryId,
    questions: &[Choice],
    busy: Option<&str>,
) -> Option<DialogReply> {
    let mut drafts = cards::of(app, session)
        .drafts
        .remove(&dialog)
        .unwrap_or_default();
    let mut wanted = app.asked.takes_field(&(session.to_owned(), Some(dialog)));
    drafts.resize(questions.len(), Draft::default());
    let count = questions.len();
    for (index, (choice, draft)) in questions.iter().zip(&mut drafts).enumerate() {
        if index > 0 {
            ui.add_space(4.0);
            kit::divider(ui);
            ui.add_space(4.0);
        }
        let place = (count > 1).then(|| format!("Question {} of {count}", index + 1));
        ui.push_id(index, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            question(
                ui,
                (session, dialog, index),
                choice,
                draft,
                place,
                busy.is_none(),
                std::mem::take(&mut wanted),
            );
        });
    }
    let missing: Vec<_> = drafts
        .iter()
        .enumerate()
        .filter(|(_, draft)| !draft.is_answer())
        .map(|(index, _)| (index + 1).to_string())
        .collect();
    let left = match missing.len() {
        0 => None,
        _ if count == 1 => Some("Choose or write an answer first".to_owned()),
        1 => Some(format!("Still without an answer: question {}", missing[0])),
        _ => Some(format!(
            "Still without an answer: questions {}",
            missing.join(", ")
        )),
    };
    let pin = cards::needs_pin(app, session);
    let about = left.as_ref().map_or_else(
        || {
            format!(
                "The agent goes on with it at once, and the same question in its terminal \
                 closes.{pin}"
            )
        },
        |left| format!("{left}.{pin}"),
    );
    let send = Button::new(if count == 1 {
        "Send answer"
    } else {
        "Send answers"
    })
    .icon(icons::PAPER_PLANE_RIGHT)
    .primary()
    .blocked(busy.or(left.as_deref()));
    let sent = cards::press(ui, send, &about);
    let reply = sent.then(|| DialogReply::Picks(drafts.iter().map(Draft::pick).collect()));
    if drafts.iter().any(|draft| *draft != Draft::default()) {
        cards::of(app, session).drafts.insert(dialog, drafts);
    }
    reply
}

/// `place` counts the question, if there are several. `wanted` gives its first
/// part the focus.
#[allow(clippy::too_many_arguments)]
fn question(
    ui: &mut Ui,
    id: (&str, EntryId, usize),
    choice: &Choice,
    draft: &mut Draft,
    place: Option<String>,
    enabled: bool,
    mut wanted: bool,
) {
    let p = Palette::of(ui);
    let has_options = !choice.options.is_empty();
    let how = match choice.several {
        true => "choose one or more",
        false => "choose one",
    };
    let topic = Some(text::one_line(&choice.header, 60)).filter(|topic| !topic.is_empty());
    let facts = [place, topic, has_options.then(|| how.into())];
    kit::details(
        ui,
        facts.into_iter().flatten().collect::<Vec<_>>().join(" · "),
    );
    let asked = RichText::new(text::clean(&choice.text)).font(theme::medium(theme::BODY));
    ui.add(
        Label::new(look::lined(asked.color(p.text)))
            .wrap()
            .selectable(true),
    );
    let mut offer = |ui: &mut Ui, chosen, label: &str, about: &str| {
        let several = choice.several;
        let offer = Offer {
            several,
            chosen,
            enabled,
            label,
            about,
        };
        let response = offer.show(ui);
        if std::mem::take(&mut wanted) {
            response.request_focus();
        }
        response.clicked()
    };
    for (option, index) in choice.options.iter().zip(0u8..) {
        let [label, about] = [&option.label, &option.description].map(|text| flat(text));
        if offer(ui, draft.options.contains(&index), &label, &about) {
            draft.toggle(index, choice.several);
        }
    }
    let own = Id::unique(("own answer", id));
    if has_options && offer(ui, draft.own, "Another answer", "In your own words.") {
        draft.toggle_own(choice.several);
        if draft.own {
            Area::focus(ui, own);
        }
    }
    let about = text::one_line(&choice.text, 80);
    let area = |ui: &mut Ui, id, hint: &str, written: &mut String| {
        let name = format!("{hint}: {about}");
        let (name, limit) = (name.as_str(), MAX_PICK);
        Area {
            id,
            hint,
            name,
            enabled,
            limit,
        }
        .show(ui, written);
    };
    if !has_options && wanted {
        Area::focus(ui, own);
    }
    if draft.own || !has_options {
        area(ui, own, "Your answer", &mut draft.other);
        draft.own = has_options || !draft.other.is_empty();
    }
    let note = Id::unique(("note", id));
    if !draft.noted {
        let add = Button::new("Add a note").icon(icons::PENCIL_SIMPLE);
        let blocked = (!enabled).then_some("It cannot be changed now");
        if !ui.add(add.bare().small().blocked(blocked)).clicked() {
            return;
        }
        draft.noted = true;
        Area::focus(ui, note);
    }
    kit::faint(ui, "Your note about this question");
    area(
        ui,
        note,
        "A note for the agent (optional)",
        &mut draft.notes,
    );
}

/// Safe to show, on as many lines as it needs and no more.
fn flat(text: &str) -> String {
    let words = text::clean(text);
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}
