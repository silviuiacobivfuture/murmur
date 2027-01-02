//! Names while the Human writes: `@` offers agents and groups, `#` the open tasks.

use eframe::egui::{Id, Key, Modifiers, Ui};
use murmur_core::Recipient;

use crate::{
    app::App,
    icons,
    kit::{self, Row, row},
    looks::Whose,
    people, text,
    theme::{self, Palette},
};

const MOST: usize = 6;
const HEIGHT: f32 = 44.0;

struct One {
    name: String,
    about: String,
    /// What goes into the text.
    put: String,
    icon: &'static str,
    /// Whose an agent is. A task has no colour.
    whose: Option<Whose>,
}

/// What is offered for the word before the cursor.
pub struct Names {
    offered: Vec<One>,
    chosen: usize,
    /// Where the word is in the text, in bytes.
    at: std::ops::Range<usize>,
}

/// The word before the cursor, if it begins with one of the two signs. The place
/// is in bytes.
fn word_before(text: &str, cursor: usize) -> Option<(char, &str, std::ops::Range<usize>)> {
    let end = text
        .char_indices()
        .nth(cursor)
        .map_or(text.len(), |(at, _)| at);
    let before = &text[..end];
    let start = before
        .rfind(|letter: char| letter.is_whitespace() || letter == '(')
        .map_or(0, |at| {
            at + before[at..].chars().next().map_or(1, char::len_utf8)
        });
    let word = &before[start..];
    let sign = word.chars().next().filter(|sign| "@#".contains(*sign))?;
    let letters = &word[1..];
    let fits = |letter: char| letter.is_alphanumeric() || "@-".contains(letter);
    (letters.len() <= 80 && letters.chars().all(fits)).then_some((sign, letters, start..end))
}

fn offered(app: &App, sign: char, letters: &str) -> Vec<One> {
    let letters = letters.to_lowercase();
    let has = |words: &str| words.to_lowercase().contains(&letters);
    if sign == '#' {
        let tasks = app.tasks().iter();
        let tasks = tasks.filter(|task| has(&task.key) || has(&task.title));
        let one = |task: &murmur_proto::TaskInfo| One {
            name: task.key.clone(),
            about: text::plain_line(&task.title, 80),
            put: format!("#{}", task.key),
            icon: icons::CHECK_SQUARE,
            whose: None,
        };
        return tasks.take(MOST).map(one).collect();
    }
    let all = app.model.recipients().into_iter();
    let all = all.filter(|who| has(&who.to_string()) || has(&app.model.title_of(who)));
    let one = |who: Recipient| One {
        name: app.model.title_of(&who),
        about: match &who {
            Recipient::Group(name) => app.model.about_group(name),
            Recipient::Agent(address) => {
                let person = app.model.look_with(&who).person;
                format!("{address}{}", people::of(person.as_deref()))
            }
        },
        icon: app.model.look_with(&who).whose.icon(),
        whose: Some(app.model.look_with(&who).whose),
        put: who.to_string(),
    };
    all.take(MOST).map(one).collect()
}

/// Looks what to offer after the text changed. `cursor` counts letters.
pub fn offer(app: &App, text: &str, cursor: usize) -> Option<Names> {
    let (sign, letters, at) = word_before(text, cursor)?;
    let offered = offered(app, sign, letters);
    (!offered.is_empty()).then_some(Names {
        offered,
        chosen: 0,
        at,
    })
}

/// Puts a name into the text. Returns where the cursor goes, in letters.
fn put(names: &Names, index: usize, text: &mut String) -> Option<usize> {
    let one = names.offered.get(index)?;
    let (before, after) = (text.get(..names.at.start)?, text.get(names.at.end..)?);
    let start = format!("{before}{} ", one.put);
    let cursor = start.chars().count();
    *text = format!("{start}{}", after.trim_start_matches(' '));
    Some(cursor)
}

/// Takes the keys that are for the names, before the field gets them. Returns where
/// the cursor goes if one was chosen.
pub fn keys(ui: &Ui, names: &mut Option<Names>, text: &mut String) -> Option<usize> {
    let shown = names.as_mut()?;
    let pressed = |key| {
        ui.input_mut(|input| input.modifiers.is_none() && input.consume_key(Modifiers::NONE, key))
    };
    let count = shown.offered.len();
    if pressed(Key::ArrowDown) {
        shown.chosen = (shown.chosen + 1) % count;
    }
    if pressed(Key::ArrowUp) {
        shown.chosen = (shown.chosen + count - 1) % count;
    }
    if pressed(Key::Escape) {
        *names = None;
        return None;
    }
    if pressed(Key::Enter) || pressed(Key::Tab) {
        let cursor = put(shown, shown.chosen, text);
        *names = None;
        return cursor;
    }
    None
}

/// The list above the field. Returns the same as `keys`.
pub fn show(ui: &mut Ui, names: &mut Option<Names>, text: &mut String) -> Option<usize> {
    let shown = names.as_ref()?;
    let mut pressed = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    for (index, one) in shown.offered.iter().enumerate() {
        let line = Row {
            id: Id::unique(("offered", &one.put)),
            height: theme::pressable(ui, HEIGHT),
            selected: index == shown.chosen,
            bleed: 0.0,
            name: &one.name,
        };
        let drawn = row(ui, &line, |ui| {
            let p = Palette::of(ui);
            let [sign, name] = match one.whose {
                Some(whose) => [whose.color(&p); 2],
                None => [p.soft, p.text],
            };
            kit::icon_in(ui, one.icon, 18.0, sign);
            kit::text_in(ui, &one.name, theme::medium(theme::BODY), name);
            if one.about != one.name {
                kit::faint(ui, &one.about);
            }
        });
        if drawn.clicked() {
            pressed = Some(index);
        }
    }
    let cursor = put(shown, pressed?, text);
    *names = None;
    cursor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_begins_with_its_sign() {
        assert_eq!(word_before("ask @do", 7), Some(('@', "do", 4..7)));
        assert_eq!(word_before("(#SH", 4), Some(('#', "SH", 1..4)));
        assert_eq!(word_before("é @x y", 4), Some(('@', "x", 3..5)));
        for none in ["ask", "docs@desk", "@a.b", "", "@a "] {
            assert_eq!(word_before(none, none.len()), None, "{none}");
        }
    }

    #[test]
    fn a_name_takes_the_place_of_the_word() {
        let names = Names {
            offered: vec![One {
                name: "docs".into(),
                about: String::new(),
                put: "docs@desk".into(),
                icon: icons::ROBOT,
                whose: None,
            }],
            chosen: 0,
            at: 4..7,
        };
        let mut text = "ask @do about it".to_owned();
        assert_eq!(put(&names, 0, &mut text), Some(14));
        assert_eq!(text, "ask docs@desk about it");
    }
}
