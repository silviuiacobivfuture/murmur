//! Which sounds the Human hears, and on which machine, as part of the settings.

use eframe::egui::Ui;
use murmur_core::Sound;
use murmur_proto::{
    ControlAsk, QuietHours, Request, Silence, SoundAsk, SoundChange, SoundMachine, SoundState,
};

use super::{fields::setting, typed};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Select, part, segmented},
    sounds::Sounding,
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, state: &SoundState) {
    let about = "They count on all your machines. Each machine has its own volume.";
    part(ui, "sounds", "Sounds", about, |ui| {
        now(app, ui, state);
        if state.settings.on {
            machine(app, ui, state);
            machines(app, ui, state);
        }
    });
    if !state.settings.on {
        return;
    }
    part(
        ui,
        "quiet",
        "When it is quiet",
        "When murmur plays no sound.",
        |ui| {
            quiet(app, ui, state);
            let mut is_on = state.settings.not_in_front;
            kit::check(ui, &mut is_on, "No sound while I look at murmur");
            if is_on != state.settings.not_in_front && app.may_now() {
                let done = match is_on {
                    true => "No sound while you look at murmur",
                    false => "Sounds also while you look at murmur",
                };
                app.set_sounds(SoundChange::NotInFront { on: is_on }, done);
            }
        },
    );
}

/// Whether they are on, and what plays the next one. A pause begins and ends here.
fn now(app: &mut App, ui: &mut Ui, state: &SoundState) {
    kit::controls(ui, |ui| {
        kit::text(ui, "On all your machines", theme::medium(theme::BODY), None);
        let options = [(true, "On"), (false, "Off")];
        if let Some(on) = segmented(ui, &options, Some(state.settings.on))
            && on != state.settings.on
            && app.may_now()
        {
            let done = if on {
                "Sounds are on"
            } else {
                "Sounds are off"
            };
            app.set_sounds(SoundChange::On { on }, done);
        }
    });
    let (glyph, tone, words) = says(state);
    ui.horizontal_top(|ui| {
        kit::icon(ui, glyph, theme::ICON, tone);
        kit::note(ui, words);
    });
    if !state.settings.on {
        return;
    }
    kit::controls(ui, |ui| {
        if state.silence == Some(Silence::Paused) {
            let go_on = Button::new("End the pause").blocked(app.model.blocked());
            if ui.add(go_on).clicked() {
                app.set_sounds(SoundChange::Pause { until: 0 }, "Sounds are on again");
            }
            return;
        }
        let pause = Select {
            id: "pause",
            name: "Pause sounds",
            word: "Pause",
            blocked: app.model.blocked(),
        };
        let all = "On all your machines.";
        let choices = [
            ("For 30 minutes", all),
            ("For 1 hour", all),
            ("For 4 hours", all),
            ("Until tomorrow", "Until 8:00, on all your machines."),
            (typed::OTHER, "You write how long."),
        ];
        let choices = choices.map(|(name, about)| (name.to_owned(), about.to_owned()));
        match pause.show(ui, &choices, None) {
            Some(0) => app.pause_for(30),
            Some(1) => app.pause_sounds(),
            Some(2) => app.pause_for(240),
            Some(3) => app.pause_until_tomorrow(),
            Some(_) => typed::open_pause(ui),
            None => {}
        }
    });
    if state.silence != Some(Silence::Paused) {
        typed::pause(app, ui);
    }
}

/// The state as an icon and words.
fn says(state: &SoundState) -> (&'static str, Tone, String) {
    let settings = &state.settings;
    match (state.silence, &state.plays) {
        (Some(Silence::Off), _) => (icons::PROHIBIT, Tone::Plain, "You hear nothing.".into()),
        (Some(Silence::Paused), _) => {
            let until = crate::share::words::end(settings.paused_until);
            (icons::CLOCK, Tone::Warn, format!("Paused until {until}."))
        }
        (Some(Silence::QuietHours), _) => {
            let until = settings.quiet.map_or(String::new(), |hours| time(hours.to));
            let words = format!("It is quiet until {until}.");
            (icons::MOON, Tone::Plain, words)
        }
        (_, Some(place)) => {
            let on = match &place.page {
                Some(page) => format!("the page on {}", text::one_line(page, 40)),
                None => place.machine.to_string(),
            };
            let why = place.why.about();
            let words = format!("The next sound plays on {on}: {why}.");
            (icons::CHECK_CIRCLE, Tone::Good, words)
        }
        (_, None) => {
            let words = "None of your machines can play a sound now.";
            (icons::WARNING, Tone::Warn, words.into())
        }
    }
}

fn machine(app: &mut App, ui: &mut Ui, state: &SoundState) {
    let mut options = vec![(
        "The one I used last".to_owned(),
        "However long ago that was. If it is off or has no volume, another one plays.".to_owned(),
    )];
    options.extend(state.machines.iter().map(|one| {
        let about = "Always this one. If it is off or muted, another one plays.";
        (one.name.to_string(), about.to_owned())
    }));
    let chosen = state.chosen.as_ref();
    let place = state
        .machines
        .iter()
        .position(|one| Some(&one.name) == chosen);
    let current = place.map_or(0, |place| place + 1);
    let about = "";
    let word = options[current].0.clone();
    let picked = setting(ui, "Machine that plays", about, |ui| {
        let select = Select {
            id: "sound machine",
            name: &format!("Machine that plays: {word}"),
            word: &word,
            blocked: app.model.blocked(),
        };
        select.show(ui, &options, Some(current))
    });
    match picked {
        Some(0) => {
            let done = "The machine that you used last plays";
            app.set_sounds(SoundChange::Machine { machine: None }, done);
        }
        Some(place) => {
            let name = state.machines[place - 1].name.clone();
            let done = format!("{name} plays, if it is on");
            let machine = Some(name);
            app.set_sounds(SoundChange::Machine { machine }, done);
        }
        None => {}
    }
}

const VOLUMES: [(u8, &str); 4] = [(0, "None"), (30, "Low"), (60, "Medium"), (100, "High")];

/// So that the Human hears which one they chose, whatever the settings say.
pub fn play_here(app: &mut App, sound: Option<Sound>) {
    let name = app.this_machine_name();
    app.act(
        Action::Sounds(Sounding::Test(name)),
        Request::Sounds(SoundAsk::Test { sound }),
    );
}

/// The volume of each and a sound to try, since these belong to one machine.
fn machines(app: &mut App, ui: &mut Ui, state: &SoundState) {
    for one in &state.machines {
        let volume = one.volume.unwrap_or_default();
        let name = VOLUMES.iter().find(|(value, _)| *value == volume);
        let word = name.map_or_else(|| format!("{volume} %"), |(_, name)| (*name).to_owned());
        let can_hear = one.online && one.volume.is_some();
        let (chosen, plays) = setting(ui, one.name.as_str(), &about(one), |ui| {
            if !can_hear {
                return (None, false);
            }
            let named = format!("Play a sound on {}", one.name);
            let button = Button::new("Play").named(&named);
            let blocked = match volume {
                0 => Some("The volume is 0"),
                _ => app.model.blocked(),
            };
            let plays = ui.add(button.blocked(blocked)).clicked();
            let usual = VOLUMES.iter().map(|(_, name)| *name);
            let options: Vec<_> = usual
                .chain([typed::OTHER])
                .map(|name| (name.to_owned(), String::new()))
                .collect();
            let select = Select {
                id: &format!("volume {}", one.name),
                name: &format!("Volume on {}: {word}", one.name),
                word: &word,
                blocked: app.model.blocked(),
            };
            let now = VOLUMES.iter().position(|(value, _)| *value == volume);
            (select.show(ui, &options, now), plays)
        });
        if plays {
            let request = there(one, SoundAsk::Test { sound: None });
            app.act(
                Action::Sounds(Sounding::Test(one.name.to_string())),
                request,
            );
        }
        let (id, name) = (
            format!("sound {}", one.name),
            format!("Volume on {}", one.name),
        );
        if chosen == Some(VOLUMES.len()) {
            kit::edit(ui, &id, &volume.to_string());
        }
        let usual = chosen.and_then(|chosen| VOLUMES.get(chosen));
        let usual = usual.map(|(volume, word)| (*volume, word.to_lowercase()));
        let other = typed::volume(ui, &id, &name).map(|volume| (volume, format!("{volume} %")));
        if let Some((volume, word)) = usual.or(other) {
            let request = there(one, SoundAsk::Volume { volume });
            let done = format!("{name}: {word}");
            app.act(Action::Sounds(Sounding::Set(done)), request);
        }
    }
}

fn about(one: &SoundMachine) -> String {
    let what = match (&one.problem, one.volume) {
        _ if !one.online => "Offline".into(),
        (_, None) => "It did not answer. Its murmur can be too old".into(),
        (Some(problem), _) => format!("Passed over: {}", text::one_line(&problem.message, 120)),
        (None, Some(0)) => "Passed over: no volume".into(),
        (None, Some(_)) => "Can play".into(),
    };
    match (one.is_this, one.used) {
        (true, _) => format!("This machine. {what}"),
        (false, Some(used)) if one.online => {
            let used = text::when(text::now().saturating_sub(used), text::now());
            format!("{what}. Used {used}")
        }
        _ => what,
    }
}

/// Another machine does it itself, with the yes of the Human for that.
fn there(one: &SoundMachine, ask: SoundAsk) -> Request {
    let change = Request::Sounds(ask);
    match one.is_this {
        true => change,
        false => Request::Control(ControlAsk::Do {
            machine: one.name.clone(),
            room: None,
            change: Box::new(change),
            sure: false,
            password: None,
        }),
    }
}

pub fn named(sound: Option<Sound>) -> &'static str {
    match sound {
        None => "No sound",
        Some(Sound::Call) => "Call",
        Some(Sound::Message) => "Message",
        Some(Sound::Done) => "Done",
        Some(Sound::Problem) => "Problem",
        Some(Sound::Soft) => "Soft",
    }
}

fn time(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Whole hours to choose from, and a field for any minute.
fn quiet(app: &mut App, ui: &mut Ui, state: &SoundState) {
    let hours = state.settings.quiet;
    let about = "By the clock of the machine that plays.";
    let picked = setting(ui, "Quiet hours", about, |ui| {
        let options = [(true, "On"), (false, "Off")];
        segmented(ui, &options, Some(hours.is_some()))
    });
    if let Some(is_on) = picked
        && is_on != hours.is_some()
        && app.may_now()
    {
        let night = QuietHours {
            from: 22 * 60,
            to: 7 * 60,
        };
        let hours = is_on.then_some(night);
        let done = match is_on {
            true => "No sound from 22:00 to 07:00",
            false => "There are no quiet hours",
        };
        app.set_sounds(SoundChange::Quiet { hours }, done);
    }
    let Some(QuietHours { from, to }) = hours else {
        return;
    };
    let pick = |ui: &mut Ui, id: &str, now: u16, other: u16| {
        let free: Vec<u16> = (0..24)
            .map(|hour| hour * 60)
            .filter(|at| *at != other)
            .collect();
        let options: Vec<_> = free.iter().map(|at| (time(*at), String::new())).collect();
        let word = time(now);
        let select = Select {
            id,
            name: &format!("{id}: {word}"),
            word: &word,
            blocked: app.model.blocked(),
        };
        let place = free.iter().position(|at| *at == now);
        select.show(ui, &options, place).map(|picked| free[picked])
    };
    let (mut new_from, mut new_to) = (None, None);
    kit::controls(ui, |ui| {
        kit::text(ui, "From", theme::regular(theme::BODY), None);
        new_from = pick(ui, "Quiet from", from, to);
        kit::text(ui, "to", theme::regular(theme::BODY), None);
        new_to = pick(ui, "Quiet to", to, from);
        typed::quiet_button(app, ui, QuietHours { from, to });
    });
    typed::quiet(app, ui, state);
    if new_from.is_some() || new_to.is_some() {
        let hours = QuietHours {
            from: new_from.unwrap_or(from),
            to: new_to.unwrap_or(to),
        };
        let done = format!("No sound from {} to {}", time(hours.from), time(hours.to));
        app.set_sounds(SoundChange::Quiet { hours: Some(hours) }, done);
    }
}
