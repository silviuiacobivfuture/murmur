//! `murmur sounds`: which machine plays now and why, and all that can be set.

use clap::ValueEnum;
use jiff::Timestamp;
use murmur_core::Sound;
use murmur_proto::{
    Reply, Request, SoundAsk, SoundChange, SoundKind, SoundMachine, SoundReply, SoundState,
    tomorrow,
};

use super::{Outcome, finish};
use crate::{
    CliError, Env,
    args::{KindWord, Pause, SoundWord, Sounds, Switch},
    check::{Check, Tool},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone, duration},
    refused::Refused,
    table::{Cell, cell, column, table},
    text::clean,
};

pub async fn run(env: &mut Env, command: Option<Sounds>) -> Outcome {
    let Some(command) = command else {
        return show(env).await;
    };
    if env.inside_claude {
        return Err(Refused::ByHand.into());
    }
    let (change, done) = match command {
        Sounds::Test { sound } => {
            let sound = sound.and_then(chosen);
            let request = Request::Sounds(SoundAsk::Test { sound });
            return perform(env, &request, "The sound was played.").await;
        }
        Sounds::Volume { volume } => {
            let done = match volume {
                0 => "This machine plays no sounds now. Another one does.".into(),
                _ => format!("The volume is {volume}. Hear it with `murmur sounds test`."),
            };
            return perform(env, &Request::Sounds(SoundAsk::Volume { volume }), &done).await;
        }
        shared => change(env, shared)?,
    };
    if let Some(machine) = &env.on {
        return Err(CliError::Usage {
            message: format!("this is the same on all your machines, not only on {machine}"),
            fix: "leave out `--on`".into(),
        });
    }
    perform(env, &Request::Sounds(SoundAsk::Set { change }), &done).await
}

async fn perform(env: &mut Env, request: &Request, done: &str) -> Outcome {
    let reply = Daemon::connect(env).await?.perform(env, request).await?;
    finish(env, &reply, done)
}

fn chosen(word: SoundWord) -> Option<Sound> {
    Sound::from_name(word.to_possible_value()?.get_name())
}

fn kind(word: KindWord) -> Option<SoundKind> {
    SoundKind::from_name(word.to_possible_value()?.get_name())
}

/// A setting for all machines, and what to say once it is set.
fn change(env: &Env, command: Sounds) -> Result<(SoundChange, String), CliError> {
    let look = env.look();
    Ok(match command {
        Sounds::On => (
            SoundChange::On { on: true },
            "Sounds are on, on all your machines.".into(),
        ),
        Sounds::Off => (
            SoundChange::On { on: false },
            "Sounds are off, on all your machines.".into(),
        ),
        Sounds::Pause { time } => {
            let until = match time {
                Pause::Off => 0,
                Pause::Minutes(minutes) => look.now + minutes * 60_000,
                Pause::Tomorrow => tomorrow(look.now, minute(&look)),
            };
            let done = match until {
                0 => "The pause is over.".into(),
                until => format!("No sound until {}, on all your machines.", look.time(until)),
            };
            (SoundChange::Pause { until }, done)
        }
        Sounds::Quiet { hours } => {
            let done = match hours.0 {
                Some(hours) => format!("No sound from {}.", hours.to_string().replace('-', " to ")),
                None => "There are no quiet hours now.".into(),
            };
            (SoundChange::Quiet { hours: hours.0 }, done)
        }
        Sounds::InFront { sounds } => {
            let on = sounds == Switch::Off;
            let done = match on {
                true => "No sound while murmur is in front of you.",
                false => "Sounds also while murmur is in front of you.",
            };
            (SoundChange::NotInFront { on }, done.into())
        }
        Sounds::Machine { machine } if machine == "auto" => (
            SoundChange::Machine { machine: None },
            "The machine that you used last plays.".into(),
        ),
        Sounds::Machine { machine } => {
            let done = format!("{} plays, if it is on.", clean(&machine));
            let machine = Some(machine.parse()?);
            (SoundChange::Machine { machine }, done)
        }
        Sounds::Set { kind: word, sound } => {
            let kind = kind(word).ok_or(CliError::UnexpectedReply)?;
            let sound = chosen(sound);
            let done = match sound {
                Some(sound) => format!("{}: {sound}.", kind.title()),
                None => format!("{}: no sound.", kind.title()),
            };
            (SoundChange::Kind { kind, sound }, done)
        }
        Sounds::Test { .. } | Sounds::Volume { .. } => return Err(CliError::UnexpectedReply),
    })
}

fn minute(look: &Look) -> u16 {
    let now = i64::try_from(look.now).ok();
    let now = now.and_then(|now| Timestamp::from_millisecond(now).ok());
    now.map_or(0, |now| {
        let now = now.to_zoned_datetime(look.zone.clone());
        now.hour() as u16 * 60 + now.minute() as u16
    })
}

async fn show(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::Sounds(SoundAsk::Show);
    let Reply::Sounds(SoundReply::State(state)) = daemon.request(env, &request).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&state)?;
    } else {
        let text = view(&env.look(), &state);
        env.print(&text)?;
    }
    Ok(exit::OK)
}

/// For `murmur doctor`. `None` if the daemon is too old to say.
pub(super) async fn examine(env: &mut Env) -> Option<Check> {
    const NAME: &str = "Sounds";
    let mut daemon = Daemon::connect(env).await.ok()?;
    let request = Request::Sounds(SoundAsk::Show);
    let Reply::Sounds(SoundReply::State(state)) = daemon.here(env, &request).await.ok()? else {
        return None;
    };
    let this = state.machines.into_iter().find(|one| one.is_this)?;
    let Some(problem) = this.problem else {
        return Some(Check::ok(
            NAME,
            false,
            format!("{} plays them", this.player),
        ));
    };
    let code = ["sound.no_player", "sound.failed", "sound.none"];
    let code = code.into_iter().find(|code| *code == problem.code);
    Some(match code {
        Some(code) => {
            let fix = match code {
                "sound.no_player" => env.host.install(Tool::Player),
                _ => "murmur sounds test".into(),
            };
            let lost = "sounds on this machine; another one plays them";
            Check::warning(NAME, code, problem.message, lost, fix)
        }
        // Muted, or without speakers. That is how the Human wants it.
        None => Check::ok(
            NAME,
            false,
            format!("{}, so another one plays", problem.message),
        ),
    })
}

fn machine(state: &SoundState, one: &SoundMachine) -> Vec<Cell> {
    let is_next = |place: &&murmur_proto::SoundPlace| place.machine == one.name;
    let is_next = state.plays.as_ref().filter(is_next).is_some();
    let what = match (&one.problem, one.volume) {
        _ if !one.online => cell(Tone::Quiet, "offline"),
        (_, None) => cell(Tone::Quiet, "did not answer, or its murmur is too old"),
        (Some(problem), _) => cell(Tone::Warn, clean(&problem.message)),
        (None, Some(0)) => cell(Tone::Quiet, "passed over, because the volume is 0"),
        (None, _) if is_next => cell(Tone::Good, "plays the next sound"),
        (None, _) => "can play".into(),
    };
    let used = one.used.map(|used| used / 1000);
    let used = used.map_or("not known".into(), |used| match used {
        0..60 => "now".into(),
        used => format!("{} ago", duration(used)),
    });
    let name = match one.is_this {
        true => format!("{} (this one)", one.name),
        false => one.name.to_string(),
    };
    let volume = one.volume.map_or("-".into(), |volume| volume.to_string());
    vec![cell(Tone::Strong, name), volume.into(), used.into(), what]
}

pub fn view(look: &Look, state: &SoundState) -> String {
    let settings = &state.settings;
    let mut text = match (state.silence, &state.plays) {
        (Some(silence), _) if settings.on && look.now < settings.paused_until => {
            let until = look.time(settings.paused_until);
            format!("{} It ends at {until}.\n", silence.about())
        }
        (Some(silence), _) => format!("{}\n", silence.about()),
        (None, Some(place)) => {
            let page = place.page.as_ref();
            let page = page.map_or(String::new(), |page| {
                format!(", on the page of {}", clean(page))
            });
            let name = look.paint(Tone::Strong, place.machine.as_str());
            format!(
                "The next sound plays on {name}{page}: {}.\n",
                place.why.about()
            )
        }
        (None, None) => "None of your machines can play a sound now.\n".into(),
    };
    if let Some(last) = &state.last {
        let when = look.time(last.at);
        let what = last.kind.title().to_lowercase();
        text += &format!("The last one was on {} at {when}: {what}.\n", last.machine);
    }
    let rows = state.machines.iter();
    let rows: Vec<_> = rows.map(|one| machine(state, one)).collect();
    let columns = [
        column("MACHINE"),
        column("VOLUME"),
        column("USED").optional(1),
        column("STATE").flexible(),
    ];
    text += &format!("\n{}\n", table(look, &columns, &rows));
    let rows = SoundKind::ALL.map(|kind| {
        let sound = match settings.of(kind) {
            Some(sound) => sound.as_str().into(),
            None => cell(Tone::Quiet, "off"),
        };
        vec![
            cell(Tone::Strong, kind.as_str()),
            sound,
            kind.title().into(),
        ]
    });
    let columns = [column("KIND"), column("SOUND"), column("WHEN").flexible()];
    text += &format!("{}\n", table(look, &columns, &rows));
    let chosen = state.chosen.as_ref().map(ToString::to_string);
    let rows = [
        ("machine", chosen.unwrap_or("auto".into())),
        (
            "quiet hours",
            settings
                .quiet
                .map_or("off".into(), |hours| hours.to_string()),
        ),
        (
            "in front",
            match settings.not_in_front {
                true => "no sound while you look at murmur",
                false => "sounds also while you look at murmur",
            }
            .into(),
        ),
    ];
    for (name, value) in rows {
        text += &format!(
            "{}{value}\n",
            look.paint(Tone::Quiet, &format!("{name:<13}"))
        );
    }
    text +=
        &look.hint("Change them with `murmur sounds --help`. The volume belongs to one machine.");
    text
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;
    use murmur_proto::{QuietHours, SoundPlace, SoundSettings, SoundWhy};

    use super::*;

    fn look() -> Look {
        Look {
            color: false,
            shades: false,
            width: Some(100),
            now: 1_767_214_800_000,
            zone: TimeZone::UTC,
        }
    }

    fn state() -> SoundState {
        let one = |name: &str| SoundMachine {
            name: name.parse().unwrap(),
            is_this: name == "laptop",
            online: true,
            volume: Some(60),
            used: Some(3_000),
            problem: None,
            player: "pw-play".into(),
        };
        SoundState {
            settings: SoundSettings {
                quiet: QuietHours::parse("22:00-07:00"),
                ..SoundSettings::default()
            },
            chosen: None,
            silence: None,
            plays: Some(SoundPlace {
                machine: "laptop".parse().unwrap(),
                page: None,
                why: SoundWhy::Used,
            }),
            machines: vec![
                one("laptop"),
                SoundMachine {
                    volume: Some(0),
                    used: Some(7_200_000),
                    ..one("desktop")
                },
                SoundMachine {
                    online: false,
                    volume: None,
                    used: None,
                    ..one("server")
                },
            ],
            last: None,
        }
    }

    #[test]
    fn it_says_which_machine_plays_and_why() {
        let text = view(&look(), &state());
        for part in [
            "The next sound plays on laptop: you used it last.",
            "laptop (this one)",
            "passed over, because the volume is 0",
            "2h ago",
            "offline",
            "22:00-07:00",
            "An agent needs you",
        ] {
            assert!(text.contains(part), "{part:?} is not in\n{text}");
        }
    }

    #[test]
    fn a_pause_says_when_it_ends() {
        let mut state = state();
        state.settings.paused_until = look().now + 3_600_000;
        state.silence = state.settings.silence(look().now, 0);
        let text = view(&look(), &state);
        assert!(text.contains("Sounds are paused. It ends at"), "{text}");
    }
}
