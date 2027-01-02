//! `murmur tell` and `murmur router`: a message without an address. The daemon says
//! who it is for, and it is sent like any other of the Human's.

use murmur_core::Recipient;
use murmur_proto::{ROUTER_NOTE, Reply, Request, RouteAsk, RoutePlace, Routed, Sender, Tune};

use super::{Outcome, finish, send};
use crate::{
    CliError, Env,
    args::{AskFirst, Router, Tell},
    daemon::Daemon,
    error::exit,
    prompt::Offer,
    text::clean,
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
    let names = files.iter().filter_map(|file| file.file_name());
    let find = RouteAsk::Find {
        text: text.clone(),
        files: names.map(|name| name.to_string_lossy().into()).collect(),
    };
    let mut daemon = Daemon::connect(env).await?;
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

pub async fn run(env: &mut Env, args: Router) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let sets = args.wanted.over(args.model.as_ref(), &Tune::default());
    if sets.is_some() || args.when.is_none() {
        let show = Request::Route(RouteAsk::Show);
        let Reply::Router { always_ask, tune } = daemon.request(env, &show).await? else {
            return Err(CliError::UnexpectedReply);
        };
        let Some(tune) = args.wanted.over(args.model.as_ref(), &tune) else {
            return shown(env, always_ask, tune);
        };
        let done = format!("The router uses {}.", used(&tune));
        let set = Request::Route(RouteAsk::Tune { tune });
        let reply = daemon.perform(env, &set).await?;
        if args.when.is_none() {
            return finish(env, &reply, &done);
        }
    }
    let always_ask = args.when == Some(AskFirst::Always);
    let set = Request::Route(RouteAsk::Set { always_ask });
    let reply = daemon.perform(env, &set).await?;
    finish(env, &reply, meaning(always_ask))
}

fn shown(env: &mut Env, always_ask: bool, tune: Tune) -> Outcome {
    if env.json {
        env.print_json(&Reply::Router { always_ask, tune })?;
        return Ok(exit::OK);
    }
    let text = format!(
        "{}\n\nWith `murmur tell \"...\"` you write without an address. A small Claude on this \
         machine finds the room and the agent for it, and murmur sends your own words.\n\
         It uses {}. {ROUTER_NOTE}\n{}",
        meaning(always_ask),
        used(&tune),
        env.look().hint(
            "`murmur router always` shows you the address before every message, and \
             `murmur router unsure` only if murmur is not sure. `murmur router --model haiku` \
             changes the model."
        )
    );
    env.print(&text)?;
    Ok(exit::OK)
}

fn used(tune: &Tune) -> String {
    let usual = Tune {
        model: Some("sonnet".into()),
        effort: None,
    };
    clean(&tune.or(&usual).words())
}

fn meaning(always_ask: bool) -> &'static str {
    match always_ask {
        true => "murmur shows you who gets a message before it is sent.",
        false => "murmur sends a message at once if it is sure who gets it, and asks if not.",
    }
}
