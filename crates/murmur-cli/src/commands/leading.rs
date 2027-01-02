//! `murmur lead`: who leads, where, and why murmur chose it. Also which machines may start
//! one.

use murmur_core::Label;
use murmur_proto::{Leading, Reply, Request, RoleFacts, RoomAsk, Sender, StartAsk, Status};
use serde_json::json;

use super::{NO_ROOM, Outcome, finish, overview::who_leads, welcome::foreign_owner};
use crate::{
    CliError, Env, Offer,
    args::{Lead, Switch},
    daemon::{Daemon, this_machine},
    error::exit,
    look::{Look, Tone},
    refused::Refused,
    text::{clean, clean_lines, indent},
};

pub async fn run(env: &mut Env, args: Lead) -> Outcome {
    if args.notes {
        return notes(env).await;
    }
    shown(env).await
}

/// What the next lead goes on by, if this one is gone.
async fn notes(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let ask = Request::Room(RoomAsk::LeadNotes {
        from: Sender::User,
        text: None,
    });
    let Reply::LeadNotes { notes } = daemon.request(env, &ask).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&json!({ "notes": notes }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let shown = notes.iter().map(|one| {
        let title = format!("{} wrote at {}", one.by, look.time(one.at));
        format!(
            "{}{}\n",
            look.heading(&title),
            indent(&clean_lines(&one.text), 2, None)
        )
    });
    let text = match notes.is_empty() {
        true => "No lead wrote notes yet. A lead writes down what the next one needs.".into(),
        false => shown.collect::<Vec<_>>().join("\n"),
    };
    env.print(&text)?;
    Ok(exit::OK)
}

/// Who leads, and how it is doing.
pub async fn shown(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let (roles, look) = (&status.roles, env.look());
    if env.json {
        env.print_json(&json!({
            "lead": status.lead, "change": roles.lead_change, "leading": roles.leading,
            "place": roles.lead_place, "asks": roles.lead_asks,
        }))?;
        return Ok(exit::OK);
    }
    if status.room.is_none() {
        env.print(NO_ROOM)?;
        return Ok(exit::OK);
    }
    if let Some(owner) = foreign_owner(&status) {
        let text = format!("This room belongs to {owner}. Only agents of {owner} lead there.");
        env.print(&text)?;
        return Ok(exit::OK);
    }
    let words = who_leads(&status).map(|(tone, text)| look.paint(tone, &text));
    let title = look.paint(Tone::Quiet, &format!("{:<14}", "Lead"));
    let why = match (&roles.lead_change, &roles.leading) {
        (
            _,
            Leading::Away {
                missing: Some(missing),
                ..
            },
        ) => format!("{}\n", clean(missing)),
        (change, _) => {
            let change = change.as_ref().map(|change| &change.words);
            let all = change.into_iter().chain(&roles.lead_place);
            all.map(|words| format!("{}\n", clean(words))).collect()
        }
    };
    let hint = look.hint(
        "murmur chooses the lead and its machine by itself, and gives the room another one if \
         it is gone. `murmur lead --notes` shows what leads wrote down.",
    );
    env.print(&format!("{title}{}\n{why}\n{hint}", words.concat()))?;
    Ok(exit::OK)
}

pub async fn allow_start(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    allowed: Option<Switch>,
) -> Outcome {
    let Some(allowed) = allowed.map(|switch| switch == Switch::On) else {
        return show(env, status);
    };
    // Starting costs money, so an agent must not open the way to it.
    if allowed && env.inside_claude {
        return Err(Refused::ByHand.into());
    }
    let reply = daemon
        .perform(env, &Request::AllowStart { allowed })
        .await?;
    let this = this_machine(status).map_or("this machine", Label::as_str);
    let done = match allowed {
        true => format!(
            "You can start agents on {this} from any of your machines now, and from \
             your phone. If the lead of a room is gone, murmur starts a new one there by itself."
        ),
        false => format!("Your other machines cannot start a Claude on {this} any more."),
    };
    finish(env, &reply, &done)
}

/// Once after an update: the yes for this machine does more than before.
pub async fn tell_starts(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
) -> Result<(), CliError> {
    if !status.roles.tells_starts || !env.can_ask() || env.json || env.inside_claude {
        return Ok(());
    }
    let this = this_machine(status).map_or("this machine", Label::as_str);
    env.part(
        "New leads",
        &format!(
            "You allowed that a Claude may start on {this}. With this version, the permission does \
             more: if a room has no lead, murmur also starts one on {this} by itself. It uses your \
             Claude plan."
        ),
    );
    let offers = [
        Offer::new("Keep", "murmur starts a lead if a room has none."),
        Offer::new(
            "Turn off",
            "No Claude starts here, also not from your other machines or your phone.",
        ),
    ];
    let hint = "murmur agents allow-start off";
    let (request, done) = match env.choose("Keep this permission?", &offers, hint)? {
        0 => (
            Request::Start(StartAsk::Keep),
            format!("The permission stays. To take it back, run `{hint}`."),
        ),
        _ => (
            Request::AllowStart { allowed: false },
            format!(
                "No Claude starts on {this} any more. To allow it again, run `murmur agents allow-start on`."
            ),
        ),
    };
    match daemon.perform(env, &request).await {
        Ok(_) => env.note(&done),
        Err(error @ (CliError::Interrupted | CliError::Declined)) => return Err(error),
        // What was done before is fine without this. murmur asks again the next time.
        Err(error) => env.warn(&error.failure()),
    }
    Ok(())
}

/// What each machine of this Human said about it.
fn machines(status: &Status) -> impl Iterator<Item = (&Label, bool, Option<&RoleFacts>)> {
    let own = status.machines.iter().filter(|it| !it.is_foreign);
    own.map(|machine| {
        let facts = machine.facts.as_ref();
        let is_there = machine.online || machine.is_this;
        let roles = facts.and_then(|facts| facts.roles.as_ref());
        (&machine.name, is_there, roles.filter(|_| is_there))
    })
}

fn show(env: &mut Env, status: &Status) -> Outcome {
    if env.json {
        let one = |(name, is_there, roles): (&Label, bool, Option<&RoleFacts>)| {
            json!({
                "machine": name,
                "online": is_there,
                // Null if it does not say.
                "allowed": roles.map(|roles| roles.start_allowed),
                "folders": roles.map(|roles| &roles.folders),
            })
        };
        let all: Vec<_> = machines(status).map(one).collect();
        env.print_json(&json!({ "machines": all }))?;
        return Ok(exit::OK);
    }
    let text = view(&env.look(), status);
    env.print(&text)?;
    Ok(exit::OK)
}

fn view(look: &Look, status: &Status) -> String {
    let mut text = look.heading("Where you can start agents");
    for (name, is_there, roles) in machines(status) {
        let (tone, word) = match roles {
            Some(roles) if roles.start_allowed => (Tone::Good, "yes"),
            Some(_) => (Tone::Quiet, "no, not allowed there yet"),
            None if is_there => (Tone::Warn, "no, it needs a newer murmur"),
            None => (Tone::Quiet, "not now, it is offline"),
        };
        let name = look.paint(Tone::Strong, name.as_str());
        text += &format!("  {name}  {}\n", look.paint(tone, word));
        let folders = roles.filter(|roles| roles.start_allowed);
        for folder in folders.iter().flat_map(|roles| &roles.folders) {
            text += &format!("    in {}\n", clean(folder));
        }
    }
    text + "\n"
        + &look.hint(
            "`murmur agents allow-start on` allows it on the machine where you type it. Add \
             `--on` for another one. `murmur agents start` starts an agent.",
        )
}
