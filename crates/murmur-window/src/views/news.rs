//! Everything that murmur can tell the Human by itself: a switch for the pop-up and the
//! sound of each type.

use eframe::egui::Ui;
use murmur_core::{Popups, Sound};
use murmur_proto::{NewsKind, SoundChange, SoundKind, SoundState, Status};

use super::fields::setting;
use crate::{
    app::App,
    kit::{self, Button, Select, part},
    overlays, theme,
};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let about = "How murmur tells you that an agent needs you.";
    part(ui, "popups", "Pop-ups", about, |ui| {
        super::popups::show(app, ui, status.popups);
    });
    let Some(state) = known(app, ui) else { return };
    let about = "On all your machines. What you turn off here stays in murmur.";
    part(ui, "news", "What murmur tells you", about, |ui| {
        if status.popups == Popups::Off {
            let own = app.this_machine_name();
            kit::note(ui, format!("Pop-ups are off on {own}"));
        }
        if !state.settings.on {
            kit::note(ui, "Sounds are off on all your machines");
        }
        for kind in SoundKind::ALL {
            group(app, ui, &state, kind);
        }
    });
    super::sounds::show(app, ui, &state);
}

/// The settings of all machines, once they are here.
fn known(app: &mut App, ui: &mut Ui) -> Option<SoundState> {
    match app.loaded.sounds() {
        Some(Ok(state)) => return Some(state.clone()),
        Some(Err(failure)) => {
            overlays::failure_lines(ui, failure);
            if ui.add(Button::new("Try again")).clicked() {
                app.loaded.want_sounds();
            }
        }
        None => {
            kit::faint(ui, "Asking");
        }
    }
    None
}

fn group(app: &mut App, ui: &mut Ui, state: &SoundState, kind: SoundKind) {
    ui.add_space(12.0);
    // Its own line says it already.
    if NewsKind::of_group(kind).count() == 1 {
        NewsKind::of_group(kind).for_each(|news| one(app, ui, state, news));
        return;
    }
    let title = kind.title();
    let pops: Vec<_> = NewsKind::of_group(kind)
        .filter(|news| news.has_popup())
        .collect();
    let blocked = app.model.blocked();
    let chosen = kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let mut chosen = None;
            // For a single type, its own switch is enough.
            if pops.len() > 1 {
                for (on, word) in [(false, "All off"), (true, "All on")] {
                    let is_so = pops.iter().all(|news| state.settings.pops_up(*news) == on);
                    let named = format!("{title}: all pop-ups {}", if on { "on" } else { "off" });
                    let button = Button::new(word).small().named(&named);
                    let blocked = blocked.or(is_so.then_some("They are so already"));
                    if ui.add(button.blocked(blocked)).clicked() {
                        chosen = Some(on);
                    }
                }
            }
            ui.with_layout(
                eframe::egui::Layout::left_to_right(eframe::egui::Align::Center),
                |ui| kit::text(ui, title, theme::bold(theme::BODY), None),
            );
            chosen
        })
    });
    if let Some(on) = chosen {
        let done = format!("{title}: pop-ups {}", if on { "on" } else { "off" });
        app.set_sounds(SoundChange::Popups { kind, on }, done);
    }
    for news in NewsKind::of_group(kind) {
        one(app, ui, state, news);
    }
}

fn one(app: &mut App, ui: &mut Ui, state: &SoundState, news: NewsKind) {
    let title = news.title();
    let current = state.settings.of_news(news);
    let is_shown = state.settings.pops_up(news);
    let blocked = app.model.blocked();
    let mut sounds = vec![None];
    sounds.extend(Sound::ALL.map(Some));
    let (sound, switched) = setting(ui, title, news.about(), |ui| {
        ui.push_id(news.as_str(), |ui| {
            let popup = |ui: &mut Ui| {
                let mut on = is_shown;
                let name = format!("{title}: pop-up");
                let mut check = |ui: &mut Ui| kit::check_named(ui, &mut on, "Pop-up", &name);
                news.has_popup()
                    && ui
                        .add_enabled_ui(blocked.is_none(), |ui| check(ui).clicked())
                        .inner
            };
            let sound = |ui: &mut Ui| {
                let picked = news.has_sound();
                let picked = picked.then(|| pick(ui, news, current, &sounds, blocked));
                picked.flatten()
            };
            // Below the words on a narrow window, where the sound is at the right as well.
            if ui.layout().prefer_right_to_left() {
                let picked = sound(ui);
                (picked, popup(ui))
            } else {
                let switched = popup(ui);
                (kit::right(ui, sound), switched)
            }
        })
        .inner
    });
    if switched {
        let on = !is_shown;
        let done = format!("{title}: pop-up {}", if on { "on" } else { "off" });
        app.set_sounds(SoundChange::Popup { news, on }, done);
    }
    if let Some(sound) = sound.map(|picked| sounds[picked]) {
        let done = format!("{title}: {}", super::sounds::named(sound).to_lowercase());
        app.set_sounds(SoundChange::Type { news, sound }, done);
    }
}

fn pick(
    ui: &mut Ui,
    news: NewsKind,
    current: Option<Sound>,
    sounds: &[Option<Sound>],
    blocked: Option<&'static str>,
) -> Option<usize> {
    let options: Vec<_> = sounds
        .iter()
        .map(|sound| {
            let is_usual = *sound == news.group().usual();
            let about = if is_usual { "As murmur comes." } else { "" };
            (super::sounds::named(*sound).to_owned(), about.to_owned())
        })
        .collect();
    let word = super::sounds::named(current);
    let select = Select {
        id: news.as_str(),
        name: &format!("{}: {word}", news.title()),
        word,
        blocked,
    };
    let now = sounds.iter().position(|sound| *sound == current);
    select.show(ui, &options, now)
}
