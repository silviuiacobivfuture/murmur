//! What can be set on the page of a room and of an agent: a name, what it means
//! now, and a control.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::{Address, Label, Policy};
use murmur_proto::{ApprovalOf, Author, Change, Written};

use crate::{
    app::App,
    kit::{self, Edited, Refused, Select, ValueRow},
    look, text,
    theme::{self, Palette},
};

/// Room for a control beside the words.
const SELECT: f32 = 172.0;

/// A text that says who wrote it. Returns what it is from now on, if it was changed.
pub fn written(
    ui: &mut Ui,
    room: &str,
    written: &Written,
    [name, none, help]: [&str; 3],
    most: usize,
    blocked: Option<&str>,
) -> Option<String> {
    let machine = written.machine.as_ref().map_or("", Label::as_str);
    let writer = written.by.as_ref().map(|by| match by {
        Author::Human => "Written by you".into(),
        Author::Somebody => format!("Changed on {machine}"),
        Author::Agent(agent) => format!("Written by {agent}@{machine}"),
    });
    let about = writer.map(|writer| format!("{writer}, {}", text::when(written.at, text::now())));
    let before = written.before.as_ref();
    let before = before.filter(|before| **before != written.text);
    let shown = text::clean(&written.text);
    let id = format!("{room} {name}");
    let row = ValueRow {
        none: Some(none),
        about: about.as_deref(),
        back: before.map(|_| "Put back"),
        help: Some(help),
        is_long: true,
        blocked,
        ..ValueRow::new(&id, name, &shown)
    };
    let check = |typed: &str| {
        let count = typed.chars().count();
        (count > most).then(|| Refused {
            what: format!("At most {most} characters, not {count}"),
            why: String::new(),
            instead: None,
        })
    };
    match row.show(ui, check)? {
        Edited::Saved(typed) => Some(typed),
        Edited::Back => before.cloned(),
    }
}

/// What can be set, with what it means now, and beside or below it a control.
pub fn setting<R>(ui: &mut Ui, name: &str, about: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let words = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let title = eframe::egui::RichText::new(name).font(theme::medium(theme::BODY));
        let title = title.color(Palette::of(ui).text);
        ui.add(eframe::egui::Label::new(title).wrap());
        if !about.is_empty() {
            let font = theme::regular(theme::SMALL);
            let color = Palette::of(ui).soft;
            let about = eframe::egui::RichText::new(about).font(font).color(color);
            ui.add(eframe::egui::Label::new(about).wrap());
        }
    };
    // How wide the control was in the last frame.
    let id = ui.scope_id().with(("setting", name));
    let known: Option<f32> = ui.data(|data| data.get_temp(id));
    let all = ui.available_width();
    let taken = known.unwrap_or(SELECT);
    if theme::is_small(ui) && taken > all * 0.55 {
        ui.scope(words);
        return kit::controls(ui, |ui| {
            let made = control(ui);
            ui.data_mut(|data| data.insert_temp(id, ui.min_rect().width()));
            made
        });
    }
    // As high as its words need beside the control.
    let font = theme::regular(theme::SMALL);
    let width = (all - taken - 24.0).max(80.0);
    let color = Palette::of(ui).soft;
    let high = |text: &str, font| {
        if text.is_empty() {
            return 0.0;
        }
        let lines = ui.painter().layout(text.to_owned(), font, color, width);
        lines.size().y
    };
    let title = high(name, theme::medium(theme::BODY));
    let height = (title + 4.0 + high(about, font)).max(theme::control(ui));
    kit::line(ui, height, |ui| {
        kit::right(ui, |ui| {
            let made = control(ui);
            let used = all - ui.available_width();
            if known.is_none_or(|known| (known - used).abs() > 1.0) {
                ui.data_mut(|data| data.insert_temp(id, used));
                ui.ctx().request_repaint();
            }
            ui.add_space(12.0);
            ui.with_layout(Layout::top_down(Align::Min), words);
            made
        })
    })
}

/// The first choice sets nothing, with its name and meaning in `none`.
pub fn approval_menu(
    app: &mut App,
    ui: &mut Ui,
    name: &str,
    current: Option<Policy>,
    none: (&str, &str),
    of: ApprovalOf<Address, Label>,
) {
    let policies = [
        None,
        Some(Policy::Ask),
        Some(Policy::Auto),
        Some(Policy::Inbox),
        Some(Policy::Block),
    ];
    let options = policies.map(|policy| match policy {
        None => (none.0.to_owned(), none.1.to_owned()),
        Some(policy) => {
            let about = look::explain_policy(policy);
            (look::policy(policy).word.into(), about.to_owned())
        }
    });
    let word = current.map(|policy| look::policy(policy).word);
    let word = word.as_deref().unwrap_or(none.0);
    let select = Select {
        id: "approval",
        name: &format!("{name}: {word}"),
        word,
        blocked: app.model.blocked(),
    };
    let now = policies.iter().position(|policy| *policy == current);
    if let Some(policy) = select
        .show(ui, &options, now)
        .map(|chosen| policies[chosen])
    {
        app.propose(Change::Approval { of, policy });
    }
}
