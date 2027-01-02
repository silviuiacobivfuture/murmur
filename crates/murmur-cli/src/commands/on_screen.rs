//! What murmur shows on the screen of a machine by itself, and where. The program there
//! keeps it, so the daemon asks that.

use murmur_proto::{LocalAsk, LocalScreen, Reply, Request, ScreenPart, ScreenPlace};

use super::{Outcome, there};
use crate::{
    CliError, Env,
    args::OnScreen,
    daemon::Daemon,
    look::{Look, Tone},
    text::clean,
};

pub async fn run(env: &mut Env, what: OnScreen) -> Outcome {
    there::set(env, what.machine()).await?;
    if matches!(what, OnScreen::Test { .. }) {
        return there::local(env, LocalAsk::TryScreen).await;
    }
    // What the Human does not name stays. A machine that is away cannot say what it has.
    let is_partly = matches!(
        &what,
        OnScreen::Place { edge, screen, .. } if edge.is_none() || screen.is_none()
    );
    let now = match is_partly {
        true => state(env).await.ok().flatten(),
        false => None,
    };
    let now = now.map(|screen| screen.settings).unwrap_or_default();
    match what.change(&now) {
        Some(change) => there::local(env, LocalAsk::Screen { change }).await,
        None => Err(CliError::UnexpectedReply),
    }
}

/// `None` from a murmur that does not know it yet.
pub async fn state(env: &mut Env) -> Result<Option<LocalScreen>, CliError> {
    let mut daemon = Daemon::connect(env).await?;
    match daemon.request(env, &Request::Local(LocalAsk::Look)).await? {
        Reply::Local(reply) => Ok(reply.place.and_then(|place| place.screen)),
        _ => Err(CliError::UnexpectedReply),
    }
}

fn place(place: ScreenPlace) -> String {
    let monitor = match place.monitor {
        murmur_proto::OnMonitor::Pointer => "the screen that you work on",
        murmur_proto::OnMonitor::Main => "the main screen",
    };
    format!("{}, {} points, {monitor}", place.spot.as_str(), place.edge)
}

/// Name and value of each setting.
pub fn rows(screen: &LocalScreen) -> Vec<(&'static str, String)> {
    let settings = &screen.settings;
    let switch = |on| if on { "on" } else { "off" }.to_owned();
    vec![
        ("box style", settings.style.as_str().to_owned()),
        ("box place", place(settings.place(ScreenPart::Boxes))),
        ("progress card", switch(settings.progress)),
        ("paste-at-cursor", switch(settings.paste)),
        ("stream-keys", switch(settings.streams)),
        (
            "progress place",
            place(settings.place(ScreenPart::Progress)),
        ),
    ]
}

pub fn view(look: &Look, screen: &LocalScreen) -> String {
    let mut text = look.heading("On the screen of this machine");
    for (name, value) in rows(screen) {
        let name = look.paint(Tone::Quiet, &format!("{name:<16}"));
        text += &format!("{name}{value}\n");
    }
    if let Some(problem) = &screen.problem {
        let (what, why) = (clean(&problem.message), clean(&problem.why));
        text += &look.hint(&format!("{what}: {why}."));
    }
    text + &look.hint("See both places with `murmur notifications test`.")
}
