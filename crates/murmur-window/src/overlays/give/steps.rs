//! The first three steps: who, what and where, and how long.

use eframe::egui::Ui;
use murmur_core::Label;
use murmur_proto::{Danger, HumanInfo, ShareLevel};

use super::{Give, Time, Whom, length, own};
use crate::{
    app::App,
    kit::{self, Offer},
    share::words,
    text,
    views::humans::is_there,
};

pub fn choice(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        kit::heading(ui, title);
        contents(ui);
    });
}

/// One of several, which gets the keys if it `begins`. Returns whether it was chosen now.
pub fn one(ui: &mut Ui, begins: bool, chosen: bool, label: &str, about: &str) -> bool {
    let offer = Offer {
        several: false,
        chosen,
        enabled: true,
        label,
        about,
        key: None,
    };
    let response = offer.show(ui);
    if begins {
        response.request_focus();
    }
    response.clicked()
}

pub fn tick(ui: &mut Ui, chosen: bool, label: &str, about: &str) -> bool {
    let offer = Offer {
        several: true,
        chosen,
        enabled: true,
        label,
        about,
        key: None,
    };
    offer.show(ui).clicked()
}

fn can(level: ShareLevel) -> &'static str {
    match level {
        ShareLevel::View => "Sees the messages, notices and questions of your agents. You decide.",
        ShareLevel::Answer => "Also allows, denies and answers. Cannot write to your agents.",
        ShareLevel::Full => "Also writes to your agents, and starts, stops and changes them.",
    }
}

/// What a danger is, for the one who says whether it still asks them.
pub fn about(danger: Danger) -> &'static str {
    match danger {
        Danger::StartUnasked => {
            "It starts the way it ran before, also without questions if it ran so."
        }
        Danger::LooserPolicy => "So that messages reach an agent with fewer questions.",
        Danger::RemoveAgent => "It leaves the room.",
    }
}

/// The other people of the room who have a name.
fn others(app: &App) -> Vec<(HumanInfo, Label)> {
    let status = app.model.status.as_ref();
    let all = status.into_iter().flat_map(|status| &status.humans);
    let all = all.filter(|human| !human.is_you);
    all.filter_map(|human| Some((human.clone(), human.name.clone()?)))
        .collect()
}

impl Give {
    pub(super) fn persons(&mut self, app: &App, ui: &mut Ui) {
        let others = others(app);
        let humans = app.model.status.iter().flat_map(|status| &status.humans);
        let humans: Vec<_> = humans.collect();
        let is_owner = humans.iter().find(|one| one.is_you);
        let is_owner = is_owner.is_none_or(|own| own.is_owner);
        let has_unnamed = humans.iter().any(|one| !one.is_you && one.name.is_none());
        // Nobody is chosen yet, and the keys begin at the first one.
        let mut begins = std::mem::take(&mut self.focus);
        choice(ui, "Who is it for?", |ui| {
            for (human, name) in &others {
                let is_it = self.whom == Some(Whom::Known(name.clone()));
                let there = match is_there(app, human) {
                    true => "Online",
                    false => "Offline",
                };
                let about = match app.shares.given_to(&app.here(), name) {
                    Some(share) => format!("{there}. {} now", share.level.name()),
                    None => format!("{there}. In this room, own agents only"),
                };
                let begins = (is_it || self.whom.is_none()) && std::mem::take(&mut begins);
                if one(ui, begins, is_it, name.as_str(), &about) {
                    // Who has access already is changed, and not given the same again.
                    *self = Self {
                        step: 1,
                        first: 1,
                        focus: false,
                        ..Self::new(app, Some(name))
                    };
                }
            }
            if is_owner {
                let is_it = self.whom == Some(Whom::New);
                let about = "You invite them first. When they are in the room, you can give them \
                             access.";
                if one(
                    ui,
                    std::mem::take(&mut begins),
                    is_it,
                    "Somebody new",
                    about,
                ) {
                    (self.whom, self.from) = (Some(Whom::New), None);
                }
            }
            if has_unnamed {
                let words = "One person in this room has no name yet. They must choose one first.";
                kit::note(ui, words);
            }
            if others.is_empty() && !is_owner {
                let words = "Nobody else with a name is in this room. Only its owner can invite \
                             people.";
                kit::note(ui, words);
            }
        });
    }

    pub(super) fn levels(&mut self, app: &App, ui: &mut Ui) {
        let title = format!("What may {} do?", self.name());
        choice(ui, &title, |ui| {
            for level in ShareLevel::ALL {
                let is_it = self.level == level;
                let begins = is_it && std::mem::take(&mut self.focus);
                if one(ui, begins, is_it, level.name(), can(level)) {
                    self.level = level;
                }
            }
        });
        kit::note(
            ui,
            "Never: your other rooms, password, PIN, clipboard, machine settings, SSH and \
             terminals.",
        );
        choice(ui, "On which machines?", |ui| {
            let own = own(app);
            for machine in &own {
                let mut about = text::plural(machine.agents.len() as u64, "agent", "agents");
                if !machine.online {
                    about.push_str(", offline now");
                }
                let is_on = self.machines.contains(&machine.name);
                if tick(ui, is_on, machine.name.as_str(), &about) {
                    match is_on {
                        true => self.machines.remove(&machine.name),
                        false => self.machines.insert(machine.name.clone()),
                    };
                }
            }
            if own.is_empty() {
                kit::note(ui, "No machine of yours is in this room.");
            }
            let words = "A machine that you add to the room later is not included.";
            kit::note(ui, words);
        });
    }

    pub(super) fn times(&mut self, ui: &mut Ui) {
        choice(ui, "For how long?", |ui| {
            let now = self.from.as_ref().map(|from| from.until);
            if let Some(until) = now {
                let label = match until {
                    Some(until) => format!("As it is now, until {}", words::end(until)),
                    None => "As it is now, until I end it".into(),
                };
                let is_it = self.time == Time::Kept;
                let begins = is_it && std::mem::take(&mut self.focus);
                if one(ui, begins, is_it, &label, "") {
                    self.time = Time::Kept;
                }
            }
            for time in Time::ALL {
                // The same is there already.
                if time == Time::Open && now == Some(None) {
                    continue;
                }
                let label = match time.millis() {
                    Some(millis) => {
                        format!(
                            "{}, until {}",
                            time.name(),
                            words::end(text::now() + millis)
                        )
                    }
                    None => time.name().into(),
                };
                let is_it = self.time == time;
                let begins = is_it && std::mem::take(&mut self.focus);
                if one(ui, begins, is_it, &label, "") {
                    self.time = time;
                }
            }
            if self.time == Time::Other {
                length::field(ui, &mut self.other);
            }
        });
        kit::note(ui, "You can end it at any time.");
        if self.level != ShareLevel::Full {
            return;
        }
        choice(ui, "These still ask you", |ui| {
            let all = [
                Danger::StartUnasked,
                Danger::LooserPolicy,
                Danger::RemoveAgent,
            ];
            for danger in all {
                let is_trusted = self.trusted.contains(&danger);
                let more = match danger {
                    Danger::StartUnasked => format!(" {}", about(danger)),
                    _ => String::new(),
                };
                let about = match is_trusted {
                    true => format!("{} does this without you.{more}", self.name()),
                    false => about(danger).into(),
                };
                if tick(ui, !is_trusted, words::danger(danger), &about) {
                    match is_trusted {
                        true => self.trusted.retain(|one| *one != danger),
                        false => self.trusted.push(danger),
                    }
                }
            }
        });
    }
}
