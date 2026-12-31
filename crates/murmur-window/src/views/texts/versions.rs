//! Older versions of a text: who wrote each, where and when, what it would change, and
//! the way back to it.

use eframe::egui::{Id, Layout, Ui};
use murmur_proto::{Author, ContextAsk, ContextVersion};

use super::{doc, plain, sign, writer};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Row, row},
    text::{self, one_line},
    texts::Telling,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let doc = doc(app);
    let info = doc.info.as_ref();
    let versions = info.map_or(Vec::new(), |info| info.versions.clone());
    let wanted = doc.version.clone();
    if let Some(one) = versions.iter().find(|one| Some(&one.id) == wanted.as_ref()) {
        return old(
            app,
            ui,
            one,
            versions.first().map(|now| &now.id) == Some(&one.id),
        );
    }
    if versions.is_empty() {
        kit::note(
            ui,
            "Nobody wrote this text yet. Each saved text appears here.",
        );
        return;
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (index, one) in versions.iter().enumerate() {
            if version(ui, one, index == 0) {
                self::doc(app).version = Some(one.id.clone());
            }
        }
    });
    kit::note(
        ui,
        "murmur keeps the last 20. Going back makes a new version, so nothing is lost.",
    );
}

fn who(one: &ContextVersion) -> String {
    let when = text::when(one.at, text::now());
    format!("{}, {when}", writer(&one.by, one.machine.as_ref()))
}

fn version(ui: &mut Ui, one: &ContextVersion, is_now: bool) -> bool {
    let who = who(one);
    let mut about = Vec::new();
    if let (Author::Human, Some(machine)) = (&one.by, &one.machine) {
        about.push(format!("on {machine}"));
    }
    if let Some(from) = &one.from {
        about.push(format!("proposed by {}", one_line(from, 60)));
    }
    about.push(match one.text.chars().count() {
        0 => "removed".into(),
        count => format!("{count} characters"),
    });
    let about = about.join(" · ");
    let start = if is_now { "The text of now: " } else { "" };
    let line = Row {
        id: Id::unique(("text version", &one.id)),
        height: if one.unseen { 76.0 } else { 56.0 },
        selected: false,
        bleed: kit::PADDING,
        name: &format!("{start}{who}, {about}"),
    };
    let response = row(ui, &line, |ui| {
        let (glyph, tone) = match is_now {
            true => (icons::CHECK_CIRCLE, Tone::Good),
            false => (icons::CLOCK, Tone::Plain),
        };
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        kit::right(ui, |ui| {
            kit::leads(ui);
            if is_now {
                let small = theme::regular(theme::SMALL);
                kit::text(ui, "Counts now", small, Some(Tone::Good));
            }
            ui.with_layout(Layout::top_down(eframe::egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(9.0);
                kit::text(ui, &who, theme::medium(theme::BODY), None);
                kit::text(ui, &about, theme::regular(theme::SMALL), Some(Tone::Plain));
                if one.unseen {
                    let twin = "Written at the same time as the one below";
                    kit::text(ui, twin, theme::regular(theme::SMALL), Some(Tone::Warn));
                }
            });
        });
    });
    response.clicked()
}

fn old(app: &mut App, ui: &mut Ui, one: &ContextVersion, is_now: bool) {
    if ui
        .add(Button::new("All versions").icon(icons::ARROW_LEFT))
        .clicked()
    {
        doc(app).version = None;
    }
    kit::text(ui, who(one), theme::medium(theme::BODY), None);
    if one.unseen {
        let twin = "Written at the same time as the one below";
        sign(ui, icons::WARNING, Tone::Warn, twin, true);
    }
    if is_now {
        return match one.text.is_empty() {
            true => _ = kit::faint(ui, "The text is empty."),
            false => plain(ui, &one.text),
        };
    }
    kit::note(ui, "What going back would change:");
    let blocked = app.model.blocked();
    let doc = doc(app);
    kit::diff(ui, doc.now(), &one.text);
    let unsaved = doc.is_unsaved();
    let reason = blocked.or(unsaved.then_some("Save or undo your own text first"));
    let back = Button::new("Go back to this").icon(icons::ARROW_BEND_UP_LEFT);
    if ui.add(back.blocked(reason)).clicked() {
        let of = app.texts.of.clone();
        let telling = Telling::Back(app.text_key(), app.when_text_counts(&of));
        let version = Some(one.id.clone());
        app.on_text(telling, ContextAsk::Back { of, version });
    }
}
