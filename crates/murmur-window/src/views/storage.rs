//! How much this machine keeps, as part of the settings.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{Limits, Storage};

use crate::{
    app::App,
    kit::{self, Button},
    overlays::{Overlay, limits::LimitsEdit},
    text, theme,
};

/// Said while it is not shown.
pub fn in_short(app: &App) -> String {
    match app.loaded.storage() {
        Some(Ok(used)) => format!("{} used", text::size(used.bytes + used.received)),
        Some(Err(_)) => "Not known".into(),
        None => "Asking".into(),
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let used = match app.loaded.storage() {
        Some(Ok(used)) => *used,
        Some(Err(failure)) => {
            kit::note(
                ui,
                format!("{}. To fix it, {}", failure.message, failure.fix),
            );
            if ui.add(Button::new("Try again")).clicked() {
                app.loaded.want_storage();
            }
            return;
        }
        None => {
            kit::note(ui, "Loading");
            return;
        }
    };
    let entries = text::plural(used.kept, "message or clip", "messages and clips");
    let total = used.limits.bytes.map_or(String::new(), |bytes| {
        format!(", and at most {} in total", text::size(bytes))
    });
    fact(
        app,
        ui,
        "History",
        &format!("{entries}, {}", text::size(used.bytes)),
        &format!("Keeps {}{total}", kept(&used.limits)),
        Some(LimitsEdit::history(used.limits)),
    );
    kit::divider(ui);
    fact(
        app,
        ui,
        "Files",
        &files(&used),
        &automatic(&used),
        Some(LimitsEdit::files(used.files)),
    );
    kit::divider(ui);
    let (free, all) = (text::size(used.disk_free), text::size(used.disk_total));
    fact(app, ui, "Disk", &format!("{free} free of {all}"), "", None);
    kit::note(
        ui,
        format!(
            "The last 8 days and open messages are always kept. This is about {} only. To change \
             another machine, open murmur there.",
            app.this_machine_name()
        ),
    );
}

fn kept(limits: &Limits) -> String {
    let newest = |limit: Option<u32>, what: &str| match limit {
        Some(limit) => format!("the newest {limit} {what}"),
        None => format!("all {what}"),
    };
    let messages = newest(limits.messages, "messages");
    format!("{messages} per agent and {}", newest(limits.clips, "clips"))
}

fn files(used: &Storage) -> String {
    let (now, space) = (text::size(used.received), text::size(used.files.space));
    format!("{now} of {space} from other machines")
}

fn automatic(used: &Storage) -> String {
    match used.files.automatic {
        0 => "Come only when you ask for them".into(),
        largest => format!("Come by themselves up to {} each", text::size(largest)),
    }
}

fn fact(app: &mut App, ui: &mut Ui, name: &str, about: &str, more: &str, edit: Option<LimitsEdit>) {
    let blocked = app.model.blocked();
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            if let Some(edit) = edit {
                let label = format!("Change the limits for {name}");
                let change = Button::new("Change").named(&label);
                if ui.add(change.blocked(blocked)).clicked() {
                    app.overlay = Some(Overlay::Limits(edit));
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, name, theme::medium(theme::BODY), None);
                kit::faint(ui, about);
            });
        });
    });
    if !more.is_empty() {
        kit::note(ui, more);
    }
}
