//! All that can be set on a machine, the yes to set it from others, and what waits for
//! one that is off.

use murmur_core::Label;
use murmur_proto::{
    Allowed, ControlAsk, ControlReply, ControlRoom, LocalAsk, MachineSettings, Reply, Request,
    StartWindows, WaitingChange,
};

use super::{Outcome, finish, on_screen, yes};
use crate::{
    CliError, Env,
    args::{AllowControl, Switch},
    daemon::{Daemon, this_machine},
    error::exit,
    look::{Look, Tone},
    refused::Refused,
    table::{cell, column, table},
    text::{bytes, clean},
};

/// Those of the machine of `--on`, or of this one.
pub async fn get(env: &mut Env) -> Result<MachineSettings, CliError> {
    let mut daemon = Daemon::connect(env).await?;
    let machine = match env.on.clone() {
        Some(machine) => machine,
        None => here(&mut daemon).await?,
    };
    look(env, &mut daemon, machine).await
}

async fn here(daemon: &mut Daemon) -> Result<Label, CliError> {
    let status = daemon.status().await?;
    this_machine(&status).cloned().ok_or(CliError::Usage {
        message: "this machine is not in a room yet".into(),
        fix: "run `murmur setup`".into(),
    })
}

async fn look(
    env: &mut Env,
    daemon: &mut Daemon,
    machine: Label,
) -> Result<MachineSettings, CliError> {
    let ask = ControlAsk::Look {
        machine,
        room: None,
    };
    match daemon.here(env, &Request::Control(ask)).await? {
        Reply::Control(ControlReply::Settings(settings)) => Ok(*settings),
        _ => Err(CliError::UnexpectedReply),
    }
}

fn allowed(allowed: Allowed) -> &'static str {
    match allowed {
        Allowed::Yes => "yes",
        Allowed::No => "no",
        Allowed::Paused => "paused, because the PIN changed",
    }
}

/// What is chosen, and for which machines.
pub fn windows(now: &StartWindows) -> String {
    let word = if now.wanted() { "on" } else { "off" };
    match now.own {
        Some(_) => format!("{word}, for this machine only"),
        None => word.into(),
    }
}

/// `machine` is the one of `--on`.
pub fn view(look: &Look, machine: &str, settings: &MachineSettings) -> String {
    let switch = |on| if on { "on" } else { "off" };
    let set = |is_set| if is_set { "set" } else { "not set" };
    let auto = "auto".to_owned();
    let mut rows = vec![
        ("notifications", settings.popups.as_str().to_owned()),
        ("fast-sending", switch(settings.fast_sending).into()),
        ("update-check", switch(settings.update_check).into()),
        ("agent-windows", windows(&settings.start_windows)),
    ];
    if let Some(local) = &settings.local {
        rows.push(("cursor", clean(&local.cursor)));
        let screen = local.screen.iter().flat_map(on_screen::rows);
        rows.extend(screen);
        let terminal = local.terminal.as_deref().map(clean);
        rows.push(("terminal", terminal.unwrap_or(auto)));
        let keys = local.keys.as_ref();
        rows.push((
            "hotkeys",
            keys.map_or("no desktop".into(), |keys| {
                let state = match (keys.installed, keys.loaded) {
                    (false, _) => "not set up",
                    (true, Some(false)) => "set up, but the desktop does not use them yet",
                    (true, _) => "set up",
                };
                format!("{state}, on {}", clean(&keys.desktop))
            }),
        ));
    }
    let when = if settings.always_ask {
        "always"
    } else {
        "unsure"
    };
    let names: Vec<_> = settings.rooms.iter().map(|it| it.name.as_str()).collect();
    let phones: Vec<_> = settings.phones.iter().map(Label::as_str).collect();
    let nets = settings.nets.as_ref();
    let net = nets.and_then(|nets| nets.active.as_ref());
    rows.extend([
        ("router", when.into()),
        ("default PIN", set(settings.default_pin).into()),
        (
            "files",
            format!(
                "{} of {}",
                bytes(settings.storage.received),
                bytes(settings.storage.files.space)
            ),
        ),
        ("rooms", names.join(", ")),
        (
            "net",
            net.map_or("not known".into(), |net| clean(&net.tailnet)),
        ),
        (
            "page",
            settings.page.as_deref().map_or("not here".into(), clean),
        ),
        ("phones", phones.join(", ")),
        ("changes from afar", allowed(settings.control).into()),
        ("agent starts", allowed(settings.starts).into()),
        ("SSH", allowed(settings.ssh).into()),
    ]);
    let mut text = look.heading(&format!("Settings of {machine}"));
    for (name, value) in rows.iter().filter(|(_, value)| !value.is_empty()) {
        let name = look.paint(Tone::Quiet, &format!("{name:<18}"));
        text += &format!("{name}{value}\n");
    }
    text
}

pub fn rooms(look: &Look, rooms: &[ControlRoom]) -> String {
    let row = |room: &ControlRoom| {
        let id: String = room.id.chars().take(8).collect();
        vec![
            cell(Tone::Strong, room.name.as_str()),
            room.machines.to_string().into(),
            cell(Tone::Quiet, id),
        ]
    };
    let rows: Vec<_> = rooms.iter().map(row).collect();
    let columns = [column("ROOM"), column("MACHINES"), column("ID")];
    table(look, &columns, &rows)
}

/// `murmur machines allow-control`.
pub async fn allow(env: &mut Env, daemon: &mut Daemon, args: AllowControl) -> Outcome {
    let machine: Label = match args.on {
        Some(on) => on.parse()?,
        None => here(daemon).await?,
    };
    let Some(switch) = args.allowed else {
        let is = look(env, daemon, machine.clone()).await?.control;
        if env.json {
            env.print_json(&serde_json::json!({ "machine": machine, "allowed": is }))?;
        } else {
            let look = env.look();
            let text = format!("{machine} takes changes from afar: {}\n", allowed(is));
            let hint = format!("Change it with `murmur machines allow-control on --on {machine}`.");
            env.print(&(text + &look.hint(&hint)))?;
        }
        return Ok(exit::OK);
    };
    let allowed = switch == Switch::On;
    if allowed {
        if env.inside_claude {
            return Err(Refused::ByHand.into());
        }
        env.note(&format!(
            "With this, you can change the settings of {machine} from each of your machines and \
             from your phone. Each change needs the PIN. Whoever knows the PIN and has one of \
             your machines can do it too."
        ));
    }
    let request = |password, before| {
        Request::Control(ControlAsk::Allow {
            machine: machine.clone(),
            allowed,
            before,
            password,
        })
    };
    let reply = yes::say(env, daemon, request).await?;
    let done = match allowed {
        true => format!("{machine} takes changes from your other machines now."),
        false => format!("{machine} takes no changes from other machines any more."),
    };
    finish(env, &reply, &done)
}

/// `murmur machines waiting`.
pub async fn waiting(env: &mut Env, daemon: &mut Daemon, take_back: Option<String>) -> Outcome {
    if let Some(typed) = take_back {
        let all = list(env, daemon).await?;
        let mut found = all.into_iter().filter(|one| one.id.starts_with(&typed));
        // The daemon says what is wrong with one that is not there.
        let id = match (found.next(), found.next()) {
            (Some(one), None) => one.id,
            _ => typed,
        };
        let ask = Request::Control(ControlAsk::TakeBack { id });
        let reply = daemon.here(env, &ask).await?;
        return finish(env, &reply, "The change is taken back.");
    }
    let changes = list(env, daemon).await?;
    if env.json {
        env.print_json(&serde_json::json!({ "waiting": changes }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = match changes.is_empty() {
        true => "No change waits for a machine.".into(),
        false => {
            let row = |one: &WaitingChange| {
                vec![
                    cell(Tone::Quiet, one.id.chars().take(8).collect::<String>()),
                    cell(Tone::Strong, one.machine.as_str()),
                    what(&one.change).into(),
                    look.since(one.since).into(),
                    match (&one.problem, one.needs_pin) {
                        (Some(problem), _) => cell(Tone::Bad, clean(&problem.message)),
                        (None, true) => cell(Tone::Warn, "run the command again, with the PIN"),
                        (None, false) => "waits for the machine".into(),
                    },
                ]
            };
            let rows: Vec<_> = changes.iter().map(row).collect();
            let columns = [
                column("ID"),
                column("MACHINE"),
                column("CHANGE"),
                column("SINCE"),
                column("STATE").flexible(),
            ];
            let hint = "Take one back with `murmur machines waiting --take-back <id>`.";
            table(&look, &columns, &rows) + &look.hint(hint)
        }
    };
    env.print(&text)?;
    Ok(exit::OK)
}

async fn list(env: &mut Env, daemon: &mut Daemon) -> Result<Vec<WaitingChange>, CliError> {
    match daemon
        .here(env, &Request::Control(ControlAsk::Waiting))
        .await?
    {
        Reply::Control(ControlReply::Waiting { changes }) => Ok(changes),
        _ => Err(CliError::UnexpectedReply),
    }
}

fn what(change: &Request) -> &'static str {
    match change {
        Request::SetLimits { .. } => "history limits",
        Request::SetFileLimits { .. } => "file limits",
        Request::SetPopups { .. } => "notifications",
        Request::Sounds(_) => "volume of the sounds",
        Request::SetFastSending { .. } => "fast-sending",
        Request::Updates(_) => "update-check",
        Request::Route(_) => "router",
        Request::Defaults(_) => "agent-windows",
        Request::Local(LocalAsk::Screen { .. }) => "boxes and card on the screen",
        Request::Local(LocalAsk::Terminal { .. }) => "terminal",
        Request::Local(_) => "cursor",
        Request::Arrange(_) => "the room of an agent",
        _ => "a setting",
    }
}
