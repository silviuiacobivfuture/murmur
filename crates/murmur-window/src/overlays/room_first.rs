//! The PIN of a new room: the default one of this machine, a new one or none.

use eframe::egui::Ui;
use murmur_proto::{FirstPin, Secret, Template};

use crate::{
    app::App,
    kit::{self, Checked, Refused, Select},
    loaded::Defaults,
    manage::Kept,
    text, theme,
    views::fields::setting,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum From {
    Default,
    New,
    None,
}

/// What the Human chose. Until then the default counts where there is one.
#[derive(Default)]
pub struct First {
    pin: Option<From>,
    new_pin: String,
    pin_again: String,
}

impl First {
    fn pin_from(&self, now: Defaults) -> From {
        match self.pin {
            Some(From::Default) | None if now.pin => From::Default,
            Some(From::New) => From::New,
            _ => From::None,
        }
    }

    pub fn pin(&self, now: Defaults) -> Result<FirstPin, String> {
        match self.pin_from(now) {
            From::Default => Ok(FirstPin::Default),
            From::None => Ok(FirstPin::None),
            From::New if self.new_pin.is_empty() => Err("Enter the new PIN".into()),
            From::New if self.new_pin != self.pin_again => Err("The two new PINs differ".into()),
            From::New => Ok(FirstPin::New(Secret(self.new_pin.clone()))),
        }
    }

    pub fn forget(&mut self) {
        self.new_pin.clear();
        self.pin_again.clear();
    }

    pub fn choose_pin(&mut self, ui: &mut Ui, now: Defaults) {
        let current = self.pin_from(now);
        let options = [
            (From::Default, "Default"),
            (From::New, "New"),
            (From::None, "None"),
        ];
        let chosen = choose(ui, &options, current, now.pin);
        self.pin = chosen.or(self.pin);
        match self.pin_from(now) {
            From::Default => {}
            From::None => {
                kit::note(
                    ui,
                    "Without one, nothing can pass without asking you. You can set one later.",
                );
            }
            From::New => {
                Checked::new(("room edit", "new pin"), "New PIN")
                    .secret()
                    .show(ui, &mut self.new_pin);
                let differ = !self.pin_again.is_empty() && self.new_pin != self.pin_again;
                let differ = differ.then(|| Refused {
                    what: "The two new PINs differ".into(),
                    why: String::new(),
                    instead: None,
                });
                Checked::new(("room edit", "pin again"), "New PIN again")
                    .refused(differ.as_ref())
                    .secret()
                    .show(ui, &mut self.pin_again);
            }
        }
    }
}

/// One of the shown room. Without any there is nothing to choose.
pub fn choose_template(app: &App, ui: &mut Ui, chosen: &mut Option<Template>) {
    let all = app.loaded.templates();
    if all.is_empty() {
        return;
    }
    let none = (
        "No template".to_owned(),
        "The room begins empty.".to_owned(),
    );
    let options = all.iter().map(|one| {
        let about = text::plain_line(&one.template.about, 200);
        (one.template.name.to_string(), about)
    });
    let options: Vec<_> = std::iter::once(none).chain(options).collect();
    let name = chosen.as_ref().map(|one| &one.name);
    let now = name.and_then(|name| all.iter().position(|one| one.template.name == *name));
    let word = name.map_or("No template".into(), ToString::to_string);
    let about = "Its texts, roles and settings. Each setting waits for your yes.";
    let picked = setting(ui, "Template", about, |ui| {
        let select = Select {
            id: "room edit template",
            name: &format!("Template: {word}"),
            word: &word,
            blocked: None,
        };
        select.show(ui, &options, Some(now.map_or(0, |at| at + 1)))
    });
    if let Some(picked) = picked {
        let one = picked.checked_sub(1).and_then(|at| all.get(at));
        *chosen = one.map(|one| one.template.clone());
    }
}

/// Returns what was pressed, unless it is a default that is not there.
fn choose(ui: &mut Ui, options: &[(From, &str)], current: From, has_default: bool) -> Option<From> {
    let title = "PIN";
    let made = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        kit::text(ui, title, theme::medium(theme::SMALL), None);
        kit::note(ui, Kept::Pin.about());
        let chosen = ui.push_id(title, |ui| kit::segmented(ui, options, Some(current)));
        if !has_default {
            kit::note(
                ui,
                "No default PIN is set. You can set one in the settings.",
            );
        }
        chosen.inner
    });
    made.inner
        .filter(|chosen| *chosen != From::Default || has_default)
}
