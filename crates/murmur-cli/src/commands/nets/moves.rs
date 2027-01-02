//! Moves a room to another net: what it does, a second yes, and how far each machine is.

use std::time::Duration;

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::{
    LoginAsk, LoginReply, MovePreview, MoveState, NetChange, NetList, Request, RoomMove,
};
use tokio::time::sleep;

use super::list;
use crate::{
    CliError, Env,
    commands::{Outcome, password},
    daemon::{Daemon, PASSWORD},
    error::exit,
    look::{Look, Tone},
    table::{Cell, cell, column, table},
    talk::or_interrupted,
    text::clean,
};

const PAUSE: Duration = Duration::from_secs(1);
/// A machine that does not come goes back after two minutes, and that is said too.
const LOOKS: u32 = 180;

pub struct Asked {
    room: String,
    net: Label,
    stay: Vec<Label>,
}

impl Asked {
    pub fn new(room: String, net: &str, stay: &[String]) -> Result<Self, CliError> {
        let stay: Result<Vec<Label>, _> = stay.iter().map(|name| name.parse()).collect();
        Ok(Self {
            room,
            net: net.parse()?,
            stay: stay?,
        })
    }
}

pub async fn run(env: &mut Env, daemon: &mut Daemon, asked: Asked, yes: bool) -> Outcome {
    let Asked { room, net, stay } = asked;
    env.busy("Looking at your machines...");
    let ask = LoginAsk::NetPreview {
        room,
        net: net.clone(),
        stay: stay.clone(),
    };
    let LoginReply::NetPreview(preview) = daemon.ask_login(ask).await? else {
        return Err(CliError::UnexpectedReply);
    };
    let text = before(&env.err_look(), &preview);
    env.note(&text);
    if let Some(failure) = preview.blocked {
        return Err(ClientError::Refused(failure).into());
    }
    env.confirm(&format!("Move the room {} to {net}?", preview.room), yes)?;
    let change = NetChange::MoveRoom {
        room: preview.id,
        net,
        stay,
        mark: preview.mark,
    };
    go(env, daemon, change).await
}

pub async fn back(env: &mut Env, daemon: &mut Daemon, list: &NetList, yes: bool) -> Outcome {
    // Without one, the daemon says why not.
    if let Some(moving) = &list.moving
        && let Some(net) = &moving.back
    {
        env.note(
            "The machines that moved go back with the room. Their connections end for a moment.",
        );
        env.confirm(
            &format!("Take the room {} back to {net}?", moving.room),
            yes,
        )?;
    }
    go(env, daemon, NetChange::MoveBack).await
}

async fn go(env: &mut Env, daemon: &mut Daemon, change: NetChange) -> Outcome {
    let password = password::typed(env, PASSWORD)?;
    env.busy("Asking your machines...");
    daemon
        .perform(env, &Request::ChangeNets { change, password })
        .await?;
    let Some(over) = follow(env).await? else {
        env.note("It is not over yet. Run `murmur net` to see how far it is.");
        return Ok(exit::OK);
    };
    if env.json {
        env.print_json(&over)?;
    } else {
        let text = view(&env.look(), &over);
        env.print(&text)?;
    }
    let this = over.machines.iter().find(|one| one.is_this);
    Ok(match this.map(|one| &one.state) {
        Some(MoveState::Refused(_) | MoveState::WentBack) => exit::FAILED,
        _ => exit::OK,
    })
}

/// The daemon opens everything again when the net changes, so it may be away for a moment.
async fn follow(env: &mut Env) -> Result<Option<RoomMove>, CliError> {
    env.busy("Your machines switch now. This can take two minutes...");
    for _ in 0..LOOKS {
        if let Ok(mut daemon) = Daemon::connect(env).await
            && let Ok(Some(list)) = list::ask(&mut daemon).await
        {
            match list.moving {
                Some(moving) if moving.is_over => return Ok(Some(moving)),
                Some(_) => {}
                None => return Ok(None),
            }
        }
        or_interrupted(async {
            sleep(PAUSE).await;
            Ok(())
        })
        .await?;
    }
    Ok(None)
}

/// What would happen, before the second yes.
fn before(look: &Look, preview: &MovePreview) -> String {
    let from = match &preview.from {
        Some(net) => format!("from {net} "),
        None => String::new(),
    };
    let mut text = format!(
        "The room {} moves {from}to {}:\n\n",
        preview.room, preview.to
    );
    let rows = preview.machines.iter().map(|one| {
        let mut name = one.name.to_string();
        if one.is_this {
            name += " (this machine)";
        }
        if let Some(human) = &one.human {
            name += &format!(" (of {human})");
        }
        let mut fate = one.fate.words().to_owned();
        if let Some(at) = one.seen {
            fate += &format!(". Seen {}", look.time(at));
        }
        let tone = match one.fate.comes() {
            true => Tone::Good,
            false => Tone::Warn,
        };
        vec![
            cell(Tone::Strong, name),
            cell(tone, fate),
            names(&one.agents),
            names(&one.loses),
        ]
    });
    let columns = [
        column("MACHINE"),
        column("WHAT HAPPENS").flexible(),
        column("AGENTS"),
        column("ROOMS IT LOSES"),
    ];
    text += &table(look, &columns, &rows.collect::<Vec<_>>());
    text.push('\n');
    for one in &preview.machines {
        if let Some(about) = one.fate.about(&preview.to) {
            text += &format!("{}: {about}\n", one.name);
        }
    }
    for line in preview.warnings() {
        text += &format!("{line}\n");
    }
    text
}

fn names(names: &[Label]) -> Cell {
    let names: Vec<_> = names.iter().map(Label::as_str).collect();
    match names.is_empty() {
        true => cell(Tone::Quiet, "-"),
        false => names.join(", ").into(),
    }
}

/// How far a move is, or how it ended.
pub fn view(look: &Look, moving: &RoomMove) -> String {
    let mut text = format!("{}:\n", moving.title());
    for one in &moving.machines {
        text += &format!("  {}: {}\n", one.name, clean(&one.state.words()));
        if let Some(about) = one.state.about(&moving.to) {
            text += &format!("    {}\n", clean(&about));
        }
    }
    if let Some(net) = &moving.back {
        text += &look.hint(&format!("Take it back to {net} with `murmur net back`."));
    }
    text
}
