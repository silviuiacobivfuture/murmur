//! `murmur notifications`: a switch for the pop-up of each type.

use murmur_proto::{NewsKind, Reply, Request, SoundAsk, SoundChange, SoundReply, SoundSettings};

use super::{Outcome, on_screen, sounds};
use crate::{
    CliError, Env,
    args::{Switch, What},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    refused::Refused,
    table::{cell, column, table},
};

/// `murmur notifications`: every type, or the pop-up of one.
pub async fn run(env: &mut Env, set: Option<(What, Switch)>) -> Outcome {
    let Some((what, switch)) = set else {
        return list(env).await;
    };
    if env.inside_claude {
        return Err(Refused::ByHand.into());
    }
    let on = switch == Switch::On;
    let (title, change) = match what {
        What::Group(kind) => (kind.title(), SoundChange::Popups { kind, on }),
        What::Type(news) => (news.title(), SoundChange::Popup { news, on }),
    };
    let has_popup = match what {
        What::Group(kind) => NewsKind::of_group(kind).any(NewsKind::has_popup),
        What::Type(news) => news.has_popup(),
    };
    if !has_popup {
        return Err(CliError::Usage {
            message: format!("\"{title}\" never shows a pop-up. It only makes a sound"),
            fix: "choose its sound with `murmur sounds set`".into(),
        });
    }
    let done = format!("{title}: pop-up {}.", if on { "on" } else { "off" });
    sounds::perform(env, &Request::Sounds(SoundAsk::Set { change }), &done).await
}

/// A setting for all machines, and what to say once it is set.
/// The types alone, as `murmur notifications` shows them.
async fn list(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::Sounds(SoundAsk::Show);
    let Reply::Sounds(SoundReply::State(state)) = daemon.request(env, &request).await? else {
        return Err(CliError::UnexpectedReply);
    };
    // Without it, the types are still worth showing.
    let screen = on_screen::state(env).await.ok().flatten();
    if env.json {
        let mut json = serde_json::to_value(&state.settings).unwrap_or_default();
        if let (Some(all), Some(screen)) = (json.as_object_mut(), &screen) {
            all.insert("screen".into(), serde_json::json!(screen));
        }
        env.print_json(&json)?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let screen = screen.map_or(String::new(), |screen| {
        format!("\n{}", on_screen::view(&look, &screen))
    });
    let text = types(&look, &state.settings)
        + "\n"
        + &look.hint(
            "Turn one off with `murmur notifications TYPE off`. See `murmur notifications --help`.",
        )
        + &screen;
    env.print(&text)?;
    Ok(exit::OK)
}

/// Every type, with its sound and whether it shows a pop-up.
pub(super) fn types(look: &Look, settings: &SoundSettings) -> String {
    let off = || cell(Tone::Quiet, "off");
    let rows = NewsKind::ALL.map(|news| {
        let sound = match settings.of_news(news) {
            _ if !news.has_sound() => cell(Tone::Quiet, "-"),
            Some(sound) => sound.as_str().into(),
            None => off(),
        };
        let popup = match settings.pops_up(news) {
            _ if !news.has_popup() => cell(Tone::Quiet, "-"),
            true => "on".into(),
            false => off(),
        };
        vec![
            cell(Tone::Strong, news.as_str()),
            cell(Tone::Quiet, news.group().as_str()),
            popup,
            sound,
            news.title().into(),
        ]
    });
    let columns = [
        column("TYPE"),
        column("GROUP").optional(1),
        column("POP-UP"),
        column("SOUND"),
        column("WHEN").flexible(),
    ];
    table(look, &columns, &rows)
}
