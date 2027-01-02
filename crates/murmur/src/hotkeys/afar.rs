//! The hotkeys of another machine: asked for here, and told by the program there.

use clap::ArgMatches;
use murmur_cli::{Env, Look, exit};
use murmur_desktop::{hotkeys::Place, overlay::is_possible};
use murmur_proto::{
    LocalAsk, LocalKey, LocalKeys, LocalPlace, LocalScreen, MAX_KEY_TEST, Reply, Request,
};

use super::{KEYS, health::Health, rows, table};
use crate::{
    Outcome, failure,
    settings::{self, Settings},
};

/// The same on another machine, which has the keys and the desktop.
pub(super) async fn there(mut env: Env, matches: &ArgMatches) -> Outcome {
    let ask = match matches.subcommand() {
        Some(("install", options)) => {
            let keys = |option: &str| options.get_one::<String>(option).cloned();
            if options.get_flag("dry-run") {
                return Err(settings::not_there("--dry-run"));
            }
            LocalAsk::InstallKeys {
                copy: keys("copy"),
                add: keys("add"),
                paste: keys("paste"),
                window: keys("window"),
            }
        }
        Some(("test", options)) => {
            let seconds = options.get_one::<u64>("seconds").copied().unwrap_or(30);
            let seconds = seconds.min(MAX_KEY_TEST.into()) as u16;
            env.note(&format!(
                "Press the hotkeys on that machine now. The test ends after {seconds} seconds."
            ));
            LocalAsk::TestKeys { seconds }
        }
        Some(("remove", _)) => LocalAsk::RemoveKeys,
        Some(_) => return Err(settings::not_there("this command")),
        None => LocalAsk::Look,
    };
    let reply = match murmur_cli::ask(&mut env, &Request::Local(ask)).await? {
        Reply::Local(reply) => reply,
        _ => return Err(settings::odd()),
    };
    let shown = if env.json {
        env.print_json(&reply)
    } else if let Some(place) = &reply.place {
        let text = shown_there(&env.look(), place.keys.as_ref());
        env.print(&text)
    } else {
        env.print(&reply.text)
    };
    shown.map(|()| exit::OK).map_err(|error| failure(&error))
}

fn shown_there(look: &Look, keys: Option<&LocalKeys>) -> String {
    let Some(keys) = keys else {
        return "Nobody is logged in to a desktop there, so there are no hotkeys.".into();
    };
    let row = |key: &LocalKey| {
        let what = KEYS.iter().find(|(_, option, ..)| *option == key.action);
        (key.keys.clone(), what.map_or("", |(.., what)| *what))
    };
    let rows: Vec<_> = keys.keys.iter().map(row).collect();
    let mut text = look.heading("Hotkeys") + &table(look, &rows) + "\n";
    text += &look.hint(match (keys.installed, keys.loaded) {
        (false, _) => "They are not set up there. Add `install` to this command.",
        (true, Some(false)) => "The desktop there does not use them yet. Add `install`.",
        (true, _) => "They are set up there. If a key does nothing, add `test`.",
    });
    if let Some(about) = &keys.stream {
        text += &look.hint(about);
    }
    if let Some(problem) = &keys.problem {
        text += &look.hint(&format!("{}: {}.", problem.message, problem.why));
    }
    text
}

/// The program's settings and the state of the keys, for another machine.
pub(crate) fn for_afar(settings: Settings) -> LocalPlace {
    let cursor = format!("{:?}", settings.cursor).to_lowercase();
    let terminal = settings.terminal.clone();
    let screen = settings.screen;
    let health = Health::look(settings);
    let rows = rows(&health.settings.hotkeys, health.place);
    let keys = LocalKeys {
        desktop: health.place.name().into(),
        installed: health.installed,
        loaded: health.loaded,
        keys: KEYS
            .iter()
            .zip(rows)
            .map(|((_, action, ..), (keys, _))| LocalKey {
                action: (*action).into(),
                keys,
            })
            .collect(),
        second: health.has_second(),
        stream: super::stream::about(),
        problem: health.refused,
    };
    LocalPlace {
        cursor,
        terminal,
        keys: (health.place != Place::Nowhere).then_some(keys),
        at_login: None,
        screen: Some(LocalScreen {
            settings: screen,
            problem: is_possible(None).err().map(|error| failure(&error)),
        }),
    }
}
