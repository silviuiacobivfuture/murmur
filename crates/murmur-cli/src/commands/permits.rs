//! `murmur machines allow`: one yes for all that your other machines may do on a
//! machine, and what is open on each.

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::{
    Allowed, Area, ControlAsk, ControlReply, Failure, Permits, Permitted, Reply, Request, Secret,
    StartFolders, Status, permit_terms,
};

use super::{Outcome, starting};
use crate::{
    CliError, Env,
    args::{Allow, Part, Switch},
    daemon::{Daemon, this_machine},
    error::exit,
    look::{Look, Tone},
    prompt::Offer,
    refused::Refused,
    table::{Cell, cell, column, table},
    text::clean,
};

const CARE: &str = "Each use needs the PIN. Whoever knows the PIN and has one of your machines can \
                    do all of this too.";
const LATER: &str = "Later: `murmur machines allow on`.";

/// What became of one machine.
#[derive(serde::Serialize)]
struct Done {
    machine: Label,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    parts: Vec<Permitted>,
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<Failure>,
}

pub async fn run(env: &mut Env, daemon: &mut Daemon, args: Allow) -> Outcome {
    let Some(switch) = args.allowed else {
        let machines = list(env, daemon).await?;
        if env.json {
            env.print_json(&serde_json::json!({ "machines": machines }))?;
        } else {
            let text = view(&env.look(), &machines);
            env.print(&text)?;
        }
        return Ok(exit::OK);
    };
    let allow = switch == Switch::On;
    if allow && env.inside_claude {
        return Err(Refused::ByHand.into());
    }
    let status = daemon.status().await?;
    let this = this_machine(&status).cloned().ok_or(CliError::Usage {
        message: "this machine is not in a room yet".into(),
        fix: "run `murmur setup`".into(),
    })?;
    let machines = match (args.on_all, &args.on) {
        (true, _) => {
            let own = status.machines.iter().filter(|one| !one.is_foreign);
            own.map(|one| one.name.clone()).collect()
        }
        (false, Some(on)) => vec![on.parse()?],
        (false, None) => vec![this],
    };
    let mut parts = Area::ALL.to_vec();
    parts.retain(|part| !args.without.iter().any(|one| one.area() == *part));
    if parts.is_empty() {
        return Err(CliError::Usage {
            message: "nothing is left to allow".into(),
            fix: "leave out one `--without`".into(),
        });
    }
    let named = args.folders.iter().map(|one| match machines.as_slice() {
        [machine] => starting::folder(env, &status, machine, one),
        _ => starting::from_home(one),
    });
    let folders = StartFolders {
        list: named.collect(),
        any: args.any_folder,
    };
    let folders = Some(folders).filter(|folders| folders.any || !folders.list.is_empty());
    let done = match allow {
        true => open(env, daemon, &machines, &parts, folders).await?,
        false => all(env, daemon, &machines, (false, &parts, None)).await?,
    };
    tell(env, &done, allow)
}

/// Says what a yes opens, asks where agents may start, and then opens it.
async fn open(
    env: &mut Env,
    daemon: &mut Daemon,
    machines: &[Label],
    parts: &[Area],
    mut folders: Option<StartFolders>,
) -> Result<Vec<Done>, CliError> {
    let names: Vec<_> = machines.iter().map(Label::as_str).collect();
    let names = match names.split_last() {
        Some((last, before)) if !before.is_empty() => format!("{} and {last}", before.join(", ")),
        _ => names.concat(),
    };
    let chosen = folders.clone().unwrap_or_default();
    for part in parts {
        let terms = permit_terms(&names, *part, &chosen);
        env.note(&format!("- {}", terms.join(" ")));
    }
    env.note(CARE);
    if parts.contains(&Area::Starts) && folders.is_none() && env.can_ask() && !env.json {
        folders = places(env)?;
    }
    all(env, daemon, machines, (true, parts, folders)).await
}

fn places(env: &mut Env) -> Result<Option<StartFolders>, CliError> {
    let offers = [
        Offer::new(
            "Where your agents worked before",
            "And in folders that you allowed before.",
        ),
        Offer::new("Also in one more folder", "With everything in it."),
        Offer::new("In every folder", ""),
    ];
    let flag = "--folder or --any-folder";
    Ok(
        match env.choose("Where can new agents start?", &offers, flag)? {
            0 => None,
            1 => {
                let folder = env.ask_line("Folder, such as ~/work: ", "a folder", flag)?;
                Some(StartFolders {
                    list: vec![folder.trim().to_owned()],
                    any: false,
                })
            }
            _ => Some(StartFolders {
                list: Vec::new(),
                any: true,
            }),
        },
    )
}

/// One machine after the other. The PIN and the password are typed once.
async fn all(
    env: &mut Env,
    daemon: &mut Daemon,
    machines: &[Label],
    (allowed, parts, folders): (bool, &[Area], Option<StartFolders>),
) -> Result<Vec<Done>, CliError> {
    let mut password: Option<Secret> = None;
    let mut done = Vec::new();
    for machine in machines {
        loop {
            let ask = Request::Control(ControlAsk::Permit {
                machine: machine.clone(),
                allowed,
                parts: parts.to_vec(),
                folders: folders.clone(),
                password: password.clone(),
            });
            let failure = match daemon.here(env, &ask).await {
                Ok(Reply::Control(ControlReply::Permitted { parts })) => {
                    done.push(Done {
                        machine: machine.clone(),
                        parts,
                        problem: None,
                    });
                    break;
                }
                Ok(_) => return Err(CliError::UnexpectedReply),
                Err(CliError::Client(ClientError::Refused(failure))) => failure,
                Err(error) => return Err(error),
            };
            let code = failure.code.as_str();
            if matches!(code, "proof.password" | "proof.paused") && password.is_none() {
                env.note(&format!("{}. {}.", failure.message, failure.why));
                let typed = env.pin("Password of the room: ")?;
                password = typed.filter(|typed| !typed.0.is_empty());
                if password.is_some() {
                    continue;
                }
            }
            // The next machine would only count it as one more wrong one.
            let is_wrong = matches!(code, "proof.wrong_pin" | "proof.wrong_password")
                || code == "pin.wrong"
                || code == "control.no_pin";
            if is_wrong || machines.len() == 1 {
                return Err(CliError::Client(ClientError::Refused(failure)));
            }
            done.push(Done {
                machine: machine.clone(),
                parts: Vec::new(),
                problem: Some(failure),
            });
            break;
        }
    }
    Ok(done)
}

/// One line for each machine, and what is missing below it.
fn tell(env: &mut Env, done: &[Done], allow: bool) -> Outcome {
    let is_bad =
        |one: &Done| one.problem.is_some() || one.parts.iter().any(|it| it.problem.is_some());
    let code = match done.iter().any(is_bad) {
        true => exit::FAILED,
        false => exit::OK,
    };
    if env.json {
        env.print_json(&serde_json::json!({ "machines": done }))?;
        return Ok(code);
    }
    let look = env.look();
    let mut text = String::new();
    for one in done {
        let fine = one.parts.iter().filter(|part| part.problem.is_none());
        let fine: Vec<_> = fine.map(|part| word(part.part)).collect();
        let state = match (fine.is_empty(), allow) {
            (true, _) => "nothing changed".into(),
            (false, true) => format!("open for {}", fine.join(", ")),
            (false, false) => format!("closed for {}", fine.join(", ")),
        };
        let mark = match is_bad(one) {
            true => look.paint(Tone::Warn, "!"),
            false => look.paint(Tone::Good, "✓"),
        };
        text += &format!("{mark} {}: {state}\n", one.machine);
        let mut said = Vec::new();
        let problems = one.parts.iter().filter_map(|part| part.problem.as_ref());
        for problem in problems.chain(&one.problem) {
            let line = match problem.code.as_str() {
                "ssh.other_room" | "start.other_pin" | "control.other_room" => format!(
                    "{}. On {}, run `murmur machines allow on` with `--room` and the name of \
                     that room, in the next 10 minutes.",
                    clean(&problem.message),
                    one.machine
                ),
                _ => format!("{}: {}.", clean(&problem.message), clean(&problem.fix)),
            };
            if !said.contains(&line) {
                text += &format!("    {}\n", look.commands(Tone::Plain, &line));
                said.push(line);
            }
        }
    }
    env.print(&text)?;
    Ok(code)
}

fn word(part: Area) -> &'static str {
    match part {
        Area::Control => "settings",
        Area::Starts => "new agents",
        Area::Ssh => "SSH",
    }
}

impl Part {
    fn area(self) -> Area {
        match self {
            Self::Control => Area::Control,
            Self::Starts => Area::Starts,
            Self::Ssh => Area::Ssh,
        }
    }
}

async fn list(env: &mut Env, daemon: &mut Daemon) -> Result<Vec<Permits>, CliError> {
    let ask = Request::Control(ControlAsk::Permits);
    match daemon.here(env, &ask).await? {
        Reply::Control(ControlReply::Permits { machines }) => Ok(machines),
        _ => Err(CliError::UnexpectedReply),
    }
}

fn view(look: &Look, machines: &[Permits]) -> String {
    let state = |one: &Permits, part: Area| -> Cell {
        let found = one.parts.iter().find(|it| it.part == part);
        match found.map(|it| it.allowed) {
            Some(Allowed::Yes) => cell(Tone::Good, "open"),
            Some(Allowed::Paused) => cell(Tone::Warn, "paused"),
            Some(Allowed::No) => cell(Tone::Quiet, "closed"),
            None => cell(Tone::Quiet, "not known"),
        }
    };
    let row = |one: &Permits| {
        let name = match one.is_this {
            true => format!("{} (this one)", one.machine),
            false => one.machine.to_string(),
        };
        let mut cells = vec![cell(Tone::Strong, name)];
        cells.extend(Area::ALL.map(|part| state(one, part)));
        let problem = one.problem.as_ref();
        cells.push(
            problem
                .map_or(String::new(), |it| clean(&it.message))
                .into(),
        );
        cells
    };
    let rows: Vec<_> = machines.iter().map(row).collect();
    let columns = [
        column("MACHINE"),
        column("SETTINGS"),
        column("NEW AGENTS"),
        column("SSH"),
        column("").flexible(),
    ];
    let is = |wanted| {
        let mut parts = machines.iter().flat_map(|one| &one.parts);
        parts.any(|part| part.allowed == wanted)
    };
    let mut text = table(look, &columns, &rows);
    if is(Allowed::Paused) {
        text += "Paused: the PIN of the room changed. Say yes again to go on.\n";
    }
    if is(Allowed::Paused) || is(Allowed::No) {
        text += &look.hint(
            "Open a machine with `murmur machines allow on --on <machine>`, or all of them with \
             `--on-all`.",
        );
    }
    text
}

/// Asks once about this machine, after setup and after an update. Nothing opens without
/// a yes, and a no is not asked again.
pub async fn offer(env: &mut Env, daemon: &mut Daemon, status: &Status) -> Result<(), CliError> {
    if !status.offers_permits || !env.can_ask() || env.json || env.inside_claude {
        return Ok(());
    }
    let Some(this) = this_machine(status).cloned() else {
        return Ok(());
    };
    env.part(
        "Your other machines",
        &format!(
            "murmur can let your other machines and your phone work on {this}: change its \
             settings, start agents, and open a terminal. Nothing of this is open without your yes."
        ),
    );
    let offers = [
        Offer::new("Not now", "murmur does not ask again."),
        Offer::new("Yes, all three", "It needs the PIN."),
        Offer::new("Yes, but without SSH", "Settings and new agents."),
    ];
    let place = env.choose("Open this machine?", &offers, "murmur machines allow on")?;
    if place == 0 {
        daemon
            .here(env, &Request::Control(ControlAsk::NotNow))
            .await?;
        env.note(LATER);
        return Ok(());
    }
    let mut parts = Area::ALL.to_vec();
    parts.retain(|part| place == 1 || *part != Area::Ssh);
    match open(env, daemon, &[this], &parts, None).await {
        Ok(done) => tell(env, &done, true).map(|_| ()),
        Err(error @ (CliError::Interrupted | CliError::Declined)) => Err(error),
        // What was done before is fine without this.
        Err(error) => {
            env.warn(&error.failure());
            env.note(LATER);
            Ok(())
        }
    }
}
