//! One question with its choices, a note and an answer of one's own.

use eframe::egui::{Id, Label, RichText, Ui};
use murmur_proto::{Choice, EntryId};

use super::draft::Draft;
use crate::{
    herdr::look,
    icons,
    kit::{self, Area, Button, Offer},
    text,
    theme::{self, Palette},
};

/// As in murmur-proto, in letters that can take four bytes each.
const MAX_PICK: usize = murmur_proto::MAX_PICK / 4 - 96;

/// How a question is shown.
pub struct Asked<'a> {
    /// The room, the dialog and the place of the question in it.
    pub id: (&'a str, EntryId, usize),
    /// Counts the question, if there are several.
    pub place: Option<String>,
    pub enabled: bool,
    /// Gives its first part the focus.
    pub wanted: bool,
    /// Whether the numbers choose.
    pub has_keys: bool,
}

/// The ID of the field for an answer of one's own.
pub fn own_field(id: (&str, EntryId, usize)) -> Id {
    Id::unique(("own answer", id))
}

/// Returns whether Enter was pressed in one of its texts.
pub fn question(ui: &mut Ui, asked: Asked<'_>, choice: &Choice, draft: &mut Draft) -> bool {
    let Asked {
        id,
        place,
        enabled,
        mut wanted,
        has_keys,
    } = asked;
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
    let mut offer = |ui: &mut Ui, number: usize, chosen, label: &str, about: &str| {
        let several = choice.several;
        let key = number.to_string();
        let key = (has_keys && number < 10).then_some(key.as_str());
        let offer = Offer {
            several,
            chosen,
            enabled,
            label,
            about,
            key,
        };
        let response = offer.show(ui);
        if std::mem::take(&mut wanted) {
            response.request_focus();
        }
        response.clicked()
    };
    for (option, index) in choice.options.iter().zip(0u8..) {
        let [label, about] = [&option.label, &option.description].map(|text| flat(text));
        if offer(
            ui,
            usize::from(index) + 1,
            draft.options.contains(&index),
            &label,
            &about,
        ) {
            draft.toggle(index, choice.several);
        }
    }
    let own = own_field(id);
    if has_options
        && offer(
            ui,
            choice.options.len() + 1,
            draft.own,
            "Another answer",
            "In your own words.",
        )
    {
        draft.toggle_own(choice.several);
        if draft.own {
            Area::focus(ui, own);
        }
    }
    let about = text::one_line(&choice.text, 80);
    let mut is_entered = false;
    let mut area = |ui: &mut Ui, id, hint: &str, written: &mut String| {
        let name = format!("{hint}: {about}");
        let (name, limit) = (name.as_str(), MAX_PICK);
        let area = Area {
            id,
            hint,
            name,
            enabled,
            limit,
            goes_on: true,
        };
        let field = area.show(ui, written);
        is_entered |= kit::is_entered(ui, &field);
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
        let add = Button::new("Add a note").icon(icons::PLUS);
        let blocked = (!enabled).then_some("It cannot be changed now");
        if !ui.add(add.small().blocked(blocked)).clicked() {
            return is_entered;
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
    is_entered
}

/// Safe to show, on as many lines as it needs and no more.
fn flat(text: &str) -> String {
    let words = text::clean(text);
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}
