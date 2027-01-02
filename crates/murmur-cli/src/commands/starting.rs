//! `murmur agents start` and what belongs to it.

use std::{path::Path, time::Duration};

use murmur_core::{Address, Label};
use murmur_proto::{
    NewAgent, Reply, Request, Secret, StartAsk, StartFolder, StartFolders, StartInfo, StartReply,
    StartStep, Status, start_terms,
};

use super::{Outcome, finish, rooms, success, yes};
use crate::{
    CliError, Env,
    args::{AllowStart, EffortWord, Places, Resume, Start, Stop, Switch},
    daemon::{Daemon, this_machine},
    error::exit,
    look::Tone,
    refused::Refused,
    text::clean,
};

/// How often to look how far a start is.
const LOOK: Duration = Duration::from_millis(400);

/// `None` is what the Human chose for the machine.
pub fn way(window: bool, no_window: bool) -> Option<bool> {
    (window || no_window).then_some(window)
}

fn machine(status: &Status, on: Option<&str>) -> Result<Label, CliError> {
    match on {
        Some(name) => Ok(name.parse()?),
        None => this_machine(status)
            .cloned()
            .ok_or(CliError::UnexpectedReply),
    }
}

/// A folder as the machine understands it. The shell here has already put the home
/// folder of this machine in the place of `~`.
pub fn folder(env: &Env, status: &Status, machine: &Label, folder: &Path) -> String {
    if this_machine(status) == Some(machine) {
        return env.absolute(folder).to_string_lossy().into_owned();
    }
    from_home(folder)
}

/// With `~`, as another machine understands it.
pub fn from_home(folder: &Path) -> String {
    let home = std::env::home_dir().filter(|home| home.parent().is_some());
    match home.and_then(|home| folder.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(rest) => format!("~/{}", rest.to_string_lossy()),
        None => folder.to_string_lossy().into_owned(),
    }
}

async fn ask(env: &mut Env, daemon: &mut Daemon, ask: StartAsk) -> Result<StartReply, CliError> {
    match daemon.request(env, &Request::Start(ask)).await? {
        Reply::Start(reply) => Ok(reply),
        _ => Err(CliError::UnexpectedReply),
    }
}

pub async fn start(env: &mut Env, daemon: &mut Daemon, status: &Status, args: Start) -> Outcome {
    let machine = machine(status, args.on.as_deref())?;
    if let Some(id) = args.refuse {
        let answer = StartAsk::Answer {
            machine,
            id,
            agent: None,
        };
        ask(env, daemon, answer).await?;
        return done(env, "You said no. Nothing starts.");
    }
    let name = args.name.map(|name| name.parse()).transpose()?;
    let is_foreign = status
        .machines
        .iter()
        .any(|one| one.name == machine && one.is_foreign);
    if is_foreign || args.asker.by.is_some() {
        let wish = StartAsk::Wish {
            machine: machine.clone(),
            from: args.asker.sender()?,
            name,
            why: args.asker.why.unwrap_or_default(),
        };
        ask(env, daemon, wish).await?;
        let text =
            format!("Asked for an agent on {machine}. It starts only if its owner says yes.");
        return done(env, &text);
    }
    let project = match &args.project {
        Some(typed) => Some(rooms::project_ref(env, daemon, typed).await?),
        None => None,
    };
    let agent = NewAgent {
        folder: args.folder.map(|path| folder(env, status, &machine, &path)),
        create: args.create,
        name,
        roles: args.role.iter().filter_map(|role| role.role()).collect(),
        project,
        model: args.model,
        effort: args.effort.map(EffortWord::effort),
        window: way(args.window, args.no_window),
        lead: false,
    };
    begin(env, daemon, (machine, agent), args.wish).await
}

/// Starts it and tells how far it is, to the end.
pub async fn begin(
    env: &mut Env,
    daemon: &mut Daemon,
    (machine, agent): (Label, NewAgent),
    wish: Option<String>,
) -> Outcome {
    let on = machine.clone();
    let request = match wish {
        Some(id) => StartAsk::Answer {
            machine,
            id,
            agent: Some(agent),
        },
        None => StartAsk::New { machine, agent },
    };
    follow(env, daemon, &on, request).await
}

async fn follow(env: &mut Env, daemon: &mut Daemon, on: &Label, request: StartAsk) -> Outcome {
    let id = match daemon.request(env, &Request::Start(request)).await? {
        Reply::Start(StartReply::Begun { id }) => id,
        // A script or an agent asked for a new lead, so the Human decides.
        waits @ Reply::ChangeWaits { .. } => return finish(env, &waits, ""),
        _ => return Err(CliError::UnexpectedReply),
    };
    let mut told: Option<StartStep> = None;
    let mut hinted = String::new();
    // The news of another machine may need a moment.
    let mut missing = 0;
    loop {
        let status = daemon.status().await?;
        let Some(info) = find(&status, on, &id) else {
            missing += 1;
            if missing > 25 {
                return done(env, "It began. `murmur agents` shows it once it joined.");
            }
            tokio::time::sleep(LOOK).await;
            continue;
        };
        let is_over = info.failure.is_some() || info.step == StartStep::Joined;
        if env.json {
            if is_over {
                env.print_json(info)?;
                return Ok(if info.failure.is_some() {
                    exit::FAILED
                } else {
                    exit::OK
                });
            }
        } else {
            if told != Some(info.step) {
                told = Some(info.step);
                let line = step(on, info);
                env.note(&line);
            }
            if let Some(hint) = info.hint.as_ref().filter(|hint| hint.code != hinted) {
                hinted.clone_from(&hint.code);
                env.note(&format!("Note: {}. {}.", hint.message, hint.fix));
            }
            if let Some(failure) = &info.failure {
                return Err(CliError::Client(murmur_client::ClientError::Refused(
                    failure.clone(),
                )));
            }
        }
        if is_over {
            let who = info.name.as_ref();
            let who = who.map_or("The new lead".into(), |name| format!("{name}@{on}"));
            return done(env, &format!("{who} is in the room now."));
        }
        tokio::time::sleep(LOOK).await;
    }
}

fn find<'a>(status: &'a Status, on: &Label, id: &str) -> Option<&'a StartInfo> {
    let machine = status.machines.iter().find(|one| one.name == *on)?;
    let starts = machine.facts.as_ref()?.starts.as_ref()?;
    starts.now.iter().find(|one| one.id == id)
}

fn step(on: &Label, info: &StartInfo) -> String {
    match (info.step, info.window) {
        (StartStep::Wished, _) => format!("Waits for the owner of {on}."),
        (StartStep::Asked, true) => format!("{on} opens a window."),
        (StartStep::Asked, false) => format!("{on} starts Claude in the background."),
        (StartStep::Opened, _) => format!("The window is open on {on}."),
        (StartStep::Running, _) => "Claude runs. It joins the room next.".into(),
        (StartStep::Joined, _) => "It joined the room.".into(),
    }
}

fn done(env: &mut Env, text: &str) -> Outcome {
    if env.json {
        env.print_json(&serde_json::json!({ "done": true }))?;
    } else {
        let line = success(env, text);
        env.print(&line)?;
    }
    Ok(exit::OK)
}

pub async fn stop(env: &mut Env, daemon: &mut Daemon, args: Stop) -> Outcome {
    let agent: Address = args.agent.parse()?;
    if !args.yes.yes {
        env.note("What it is doing now is interrupted. Its conversation stays.");
    }
    env.confirm(&format!("Stop {agent}?"), args.yes.yes)?;
    let text = format!("Stopped {agent}. `murmur agents resume {agent}` starts it again.");
    ask(env, daemon, StartAsk::Stop { agent }).await?;
    done(env, &text)
}

pub async fn resume(env: &mut Env, daemon: &mut Daemon, args: Resume) -> Outcome {
    let agent: Address = args.agent.parse()?;
    let on = agent.machine.clone();
    let again = StartAsk::Again {
        agent,
        window: way(args.window, args.no_window),
    };
    follow(env, daemon, &on, again).await
}

pub async fn window(env: &mut Env, daemon: &mut Daemon, agent: &str) -> Outcome {
    let agent: Address = agent.parse()?;
    let on = agent.machine.clone();
    follow(env, daemon, &on, StartAsk::Show { agent }).await
}

pub async fn places(env: &mut Env, daemon: &mut Daemon, status: &Status, args: Places) -> Outcome {
    let machine = machine(status, args.on.as_deref())?;
    let look = env.look();
    let line = |folder: &StartFolder| {
        let path = clean(&folder.path);
        match (folder.allowed, folder.trusted) {
            (false, _) => format!("  {path}  {}\n", look.paint(Tone::Quiet, "not allowed yet")),
            (true, false) => {
                let asks = look.paint(Tone::Warn, "Claude asks if you trust it");
                format!("  {path}  {asks}\n")
            }
            (true, true) => format!("  {path}\n"),
        }
    };
    if let Some(path) = args.folder {
        let path = folder(env, status, &machine, &path);
        let browse = StartAsk::Browse {
            machine,
            folder: Some(path),
        };
        let StartReply::Folders(list) = ask(env, daemon, browse).await? else {
            return Err(CliError::UnexpectedReply);
        };
        if env.json {
            env.print_json(&list)?;
            return Ok(exit::OK);
        }
        let mut text = look.heading(&format!("Folders in {}", clean(&list.path)));
        text.extend(list.folders.iter().map(line));
        if list.more {
            text += &look.hint("There are more than murmur shows.");
        }
        env.print(&text)?;
        return Ok(exit::OK);
    }
    let on = machine.clone();
    let StartReply::Place(place) = ask(env, daemon, StartAsk::Look { machine }).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&place)?;
        return Ok(exit::OK);
    }
    let mut text = look.heading(&format!("Starting agents on {on}"));
    text += &match place.allowed {
        true if place.is_paused => format!(
            "  Allowed    paused, because the PIN changed: `murmur agents allow-start on --on {on}`\n"
        ),
        true => "  Allowed    yes\n".to_owned(),
        false => format!("  Allowed    no: `murmur agents allow-start on --on {on}`\n"),
    };
    text += &match (&place.terminal, &place.no_window) {
        (Some(terminal), _) => format!("  Window     {}\n", clean(terminal)),
        (None, Some(why)) => format!("  Window     no: {}\n", clean(&why.why)),
        (None, None) => String::new(),
    };
    text += match place.background {
        true => "  Background yes\n",
        false => "  Background no, agents need a window there\n",
    };
    text += &look.heading("Recent folders");
    text.extend(place.recent.iter().map(line));
    env.print(&text)?;
    if let Some(missing) = &place.missing {
        env.warn(missing);
    }
    Ok(exit::OK)
}

/// The yes for any own machine, after its terms.
pub async fn allow(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    args: AllowStart,
) -> Outcome {
    let allowed = args.allowed == Some(Switch::On);
    // An agent must not open the way to a program that runs with the Human's rights.
    if allowed && env.inside_claude {
        return Err(Refused::ByHand.into());
    }
    let on = machine(status, args.on.as_deref())?;
    let list = args.folders.iter();
    let folders = StartFolders {
        list: list.map(|one| folder(env, status, &on, one)).collect(),
        any: args.any_folder,
    };
    let folders = (allowed && (folders.any || !folders.list.is_empty())).then_some(folders);
    if allowed {
        // Without a proof, that machine does not say what was allowed there before.
        let terms = start_terms(
            on.as_str(),
            folders.as_ref().unwrap_or(&StartFolders::default()),
        );
        for term in terms.iter().filter(|_| folders.is_some()) {
            env.note(term);
        }
        if folders.is_none() {
            env.note(&terms.first().cloned().unwrap_or_default());
            env.note(
                "Folders that you allowed before stay, unless you took the permission back. \
                 A started Claude has your rights there.",
            );
        }
    }
    // To take it back needs nothing.
    let pin = match allowed {
        true => env.pin("PIN: ")?.ok_or(CliError::PinNeedsTerminal)?,
        false => Secret::default(),
    };
    let request = |password, before| {
        Request::Start(StartAsk::Allow {
            machine: on.clone(),
            allowed,
            folders: folders.clone(),
            pin: pin.clone(),
            before,
            password,
        })
    };
    yes::say(env, daemon, request).await?;
    let text = match allowed {
        true => format!("You can start agents on {on} now, from any of your machines."),
        false => format!("Nothing can start agents on {on} any more."),
    };
    done(env, &text)
}
