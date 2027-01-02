//! `murmur tell`: to the router if one runs, and else to whom the daemon finds at once.

use murmur_core::Recipient;
use murmur_proto::{Reply, Request, RouteAsk, RoutePlace, Routed, Sender};

use super::state;
use crate::{
    CliError, Env,
    args::Tell,
    commands::{Outcome, send},
    daemon::Daemon,
    error::exit,
    ids::short,
    prompt::Offer,
};

/// What to do where nobody can be asked.
const BY_HAND: &str = "murmur send AGENT@MACHINE";

pub async fn tell(env: &mut Env, args: Tell) -> Outcome {
    // It would go out in the Human's name.
    if env.inside_claude {
        return Err(CliError::UnnamedAgent);
    }
    if env.room.is_some() {
        return Err(CliError::Usage {
            message: "`murmur tell` looks in all of your rooms, so it takes no --room".into(),
            fix: "leave it out, or choose the agent with `murmur send`".into(),
        });
    }
    let files = send::files(env, &args.files)?;
    let text = match args.text {
        Some(text) if text != "-" => text,
        None if !files.is_empty() => String::new(),
        _ => env.read_text()?,
    };
    if text.trim().is_empty() && files.is_empty() {
        return Err(CliError::NothingToSend);
    }
    let mut daemon = Daemon::connect(env).await?;
    // Both ask to see the address first, or each message alone, which only the quick way does.
    if !args.dry_run && !args.ask_each && takes_it(env, &mut daemon).await? {
        let say = RouteAsk::Say {
            text,
            files,
            reply_to: None,
        };
        return said(env, &mut daemon, say).await;
    }
    let names = files.iter().filter_map(|file| file.file_name());
    let find = RouteAsk::Find {
        text: text.clone(),
        files: names.map(|name| name.to_string_lossy().into()).collect(),
    };
    if !env.json {
        env.busy("Looking for who gets it");
    }
    let Reply::Routed(routed) = daemon.request(env, &Request::Route(find)).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if args.dry_run {
        return show(env, routed);
    }
    if env.json && !routed.sure {
        // Nobody can be asked, so nothing is sent.
        env.print_json(&Reply::Routed(routed))?;
        return Ok(exit::FAILED);
    }
    let place = choose(env, routed)?;
    if !env.json {
        env.note(&format!("To {}", name(&place)));
    }
    // A connection is about one room, and has the PIN of that one.
    env.room = Some(place.room);
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::Send {
        from: Sender::User,
        to: Recipient::Agent(place.to),
        text,
        files,
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: !args.ask_each,
    };
    send::deliver(env, &mut daemon, &request).await
}

fn choose(env: &mut Env, routed: Routed) -> Result<RoutePlace, CliError> {
    let mut places = routed.places;
    if places.is_empty() {
        return Err(CliError::UnexpectedReply);
    }
    if routed.sure {
        return Ok(places.swap_remove(0));
    }
    if let Some(failure) = &routed.failure {
        env.warn(failure);
    }
    let offer = |place: &RoutePlace| Offer::new(name(place), about(place));
    let offers: Vec<_> = places.iter().map(offer).collect();
    let index = env.choose("Who gets it?", &offers, BY_HAND)?;
    Ok(places.swap_remove(index))
}

fn show(env: &mut Env, routed: Routed) -> Outcome {
    if env.json {
        env.print_json(&Reply::Routed(routed))?;
        return Ok(exit::OK);
    }
    if let Some(failure) = &routed.failure {
        env.warn(failure);
    }
    let mut lines = vec![match (routed.sure, routed.failure.is_some()) {
        (true, _) => "It would go to:".to_owned(),
        (false, false) => "murmur would ask you which one:".to_owned(),
        (false, true) => "You could choose one of these:".to_owned(),
    }];
    let shown = if routed.sure { 1 } else { routed.places.len() };
    for place in routed.places.iter().take(shown) {
        let about = about(place);
        let about = if about.is_empty() {
            about
        } else {
            format!("  {about}")
        };
        lines.push(format!("  {}{about}", name(place)));
    }
    lines.push("Nothing was sent.".into());
    env.print(&lines.join("\n"))?;
    Ok(exit::OK)
}

fn name(place: &RoutePlace) -> String {
    format!("{} in {}", place.to, place.room_name)
}

fn about(place: &RoutePlace) -> String {
    let lead = place.leads.then(|| "lead".to_owned());
    let parts = lead.into_iter().chain(place.project.clone());
    parts.collect::<Vec<_>>().join(", ")
}

/// Whether the router gets a message now.
async fn takes_it(env: &mut Env, daemon: &mut Daemon) -> Result<bool, CliError> {
    let (always_ask, _, router) = state(env, daemon).await?;
    Ok(router.is_here() && !always_ask)
}

async fn said(env: &mut Env, daemon: &mut Daemon, say: RouteAsk) -> Outcome {
    let reply = daemon.request(env, &Request::Route(say)).await?;
    let Reply::Sent { messages } = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let id = messages.first().map(|sent| short(sent.id));
    let text = format!(
        "The router has your message {} and finds who gets it.\n{}",
        id.unwrap_or_default(),
        env.look()
            .hint("`murmur router chat` shows who got it, and why.")
    );
    env.print(&text)?;
    Ok(exit::OK)
}
