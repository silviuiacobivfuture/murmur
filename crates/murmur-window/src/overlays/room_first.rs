//! What protects a new room: the default password and PIN of this machine, or new
//! ones.

use eframe::egui::Ui;
use murmur_proto::{FirstPin, Secret};

use crate::{
    icons,
    kit::{self, Checked, Refused},
    loaded::Defaults,
    manage::Kept,
    theme,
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
    password: Option<From>,
    pin: Option<From>,
    new_pin: String,
    pin_again: String,
}

impl First {
    pub fn takes_default(&self, now: Defaults) -> bool {
        now.password && self.password != Some(From::New)
    }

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

    /// Whether the default or a new one. The fields for a new one come below.
    pub fn choose_password(&mut self, ui: &mut Ui, now: Defaults) {
        let current = match self.takes_default(now) {
            true => From::Default,
            false => From::New,
        };
        let options = [
            (From::Default, icons::LOCK, "Default"),
            (From::New, icons::PENCIL_SIMPLE, "New"),
        ];
        let chosen = choose(ui, Kept::Password, &options, current, now.password);
        self.password = chosen.or(self.password);
    }

    pub fn choose_pin(&mut self, ui: &mut Ui, now: Defaults) {
        let current = self.pin_from(now);
        let options = [
            (From::Default, icons::LOCK, "Default"),
            (From::New, icons::PENCIL_SIMPLE, "New"),
            (From::None, icons::LOCK_OPEN, "None"),
        ];
        let chosen = choose(ui, Kept::Pin, &options, current, now.pin);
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

/// Returns what was pressed, unless it is a default that is not there.
fn choose(
    ui: &mut Ui,
    kept: Kept,
    options: &[(From, &str, &str)],
    current: From,
    has_default: bool,
) -> Option<From> {
    let title = match kept {
        Kept::Password => "Password",
        Kept::Pin => "PIN",
    };
    let made = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        kit::text(ui, title, theme::medium(theme::SMALL), None);
        kit::note(ui, kept.about());
        let chosen = ui.push_id(title, |ui| kit::segmented(ui, options, Some(current)));
        if !has_default {
            let what = kept.word();
            kit::note(
                ui,
                format!("No default {what} is set. You can set one in the settings."),
            );
        }
        chosen.inner
    });
    made.inner
        .filter(|chosen| *chosen != From::Default || has_default)
}
