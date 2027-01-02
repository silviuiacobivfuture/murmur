//! Everything that murmur can tell the Human by itself: a switch for the pop-up and the
//! sound of each type.

use eframe::egui::Ui;
use murmur_core::{Popups, Sound};
use murmur_proto::{NewsKind, SoundChange, SoundKind, SoundState, Status};

use super::{fields::setting, on_screen};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Select, icon_button, part},
    overlays, theme,
};

/// First what murmur tells, then how and where a machine shows it, and last how it sounds.
pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let about = "Counts on all your machines. What you turn off here stays in murmur.";
    let mut state = None;
    part(ui, "news", "What murmur tells you", about, |ui| {
        state = known(app, ui);
        let Some(state) = &state else { return };
        if status.popups == Popups::Off {
            let own = app.this_machine_name();
            kit::note(ui, format!("Pop-ups are off on {own}"));
        }
        if !state.settings.on {
            kit::note(ui, "Sounds are off on all your machines");
        }
        for kind in SoundKind::ALL {
            group(app, ui, state, kind);
        }
    });
    on_this_machine(app, ui, status);
    if let Some(state) = &state {
        super::sounds::show(app, ui, state);
    }
}

fn on_this_machine(app: &mut App, ui: &mut Ui, status: &Status) {
    let own = app.this_machine_name();
    let about = format!("Counts on {own} only. Whether a notification appears, and its buttons.");
    part(ui, "popups", "Pop-ups", &about, |ui| {
        super::popups::show(app, ui, status.popups);
    });
    let local = on_screen::of_this_machine(app);
    let about = format!("Counts on {own} only. Who draws the notifications.");
    part(ui, "boxes", "Look of the boxes", &about, |ui| {
        on_screen::part_of(app, ui, &local, |ui, place| {
            on_screen::of_screen(ui, place, |ui, screen| {
                on_screen::problem(ui, screen);
                on_screen::style(ui, screen)
            })
        });
    });
    let about = format!("Counts on {own} only. Click the place in the picture of the screen.");
    part(ui, "place", "Place on the screen", &about, |ui| {
        on_screen::part_of(app, ui, &local, |ui, place| {
            on_screen::of_screen(ui, place, on_screen::places)
        });
    });
    let about = format!("Counts on {own} only. What you see while files are on their way.");
    part(ui, "progress", "Progress of files", &about, |ui| {
        on_screen::part_of(app, ui, &local, |ui, place| {
            let card = on_screen::of_screen(ui, place, on_screen::progress);
            on_screen::badge(ui, place).or(card)
        });
    });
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
    let mut plays = false;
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
            let mut sound = |ui: &mut Ui| {
                if !news.has_sound() {
                    return None;
                }
                let picked = pick(ui, news, current, &sounds, blocked);
                let name = format!("Play the sound of: {title}");
                plays = current.is_some() && icon_button(ui, icons::BELL_RINGING, &name).clicked();
                picked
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
    if plays {
        super::sounds::play_here(app, current);
    }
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
