//! `murmur fix`: repairs what is broken step by step, and then says exactly what
//! is left to do, on which computer. For people who do not know murmur's parts.

use murmur_proto::Status;

use super::{Outcome, doctor, session, setup, success};
use crate::{
    CliError, Env, args,
    check::{self, Check, Level, Repair},
    daemon::Daemon,
    error::exit,
    explain,
    json::hex,
};

pub async fn run(env: &mut Env, args: args::Yes) -> Outcome {
    if env.json || (!args.yes && !env.can_ask()) {
        return Err(CliError::NeedsInput {
            what: "your answers, since it repairs one thing after the other",
            flag: "--yes, or `murmur doctor --json` to only look",
        });
    }
    env.part(
        "Repair",
        "murmur checks this computer and repairs what it can. It asks before each change, and at \
         the end it says what is left for you.",
    );
    let mut checks = wrong(env).await;
    if checks.iter().any(|check| check.repair.is_some()) {
        env.note(&check::view(&env.err_look(), &checks));
        doctor::repair(env, &checks, args.yes).await?;
        checks = wrong(env).await;
    }
    let mut status = status(env).await;
    let has_session = |status: &Option<Status>| {
        let status = status.as_ref();
        status.is_some_and(|status| status.session.is_some())
    };
    if !has_session(&status) && status.is_some() && !args.yes {
        env.note("\nThis computer is not in a session yet, so setup comes next.");
        setup::run(env, args::Setup::default()).await?;
        checks = wrong(env).await;
        status = self::status(env).await;
    }
    let steps = left(env, &checks, status.as_ref()).await;
    if steps.is_empty() {
        let text = success(env, "Everything works.");
        env.print(&text)?;
        return Ok(exit::OK);
    }
    let mut text = env.look().heading("What is left for you");
    for (index, step) in steps.iter().enumerate() {
        text += &format!("{}. {step}\n", index + 1);
    }
    env.print(text.trim_end())?;
    let broken = checks.iter().any(|check| check.level == Level::Problem);
    Ok(if broken { exit::FAILED } else { exit::OK })
}

async fn wrong(env: &mut Env) -> Vec<Check> {
    let mut checks = doctor::examine(env).await;
    checks.retain(|check| check.level != Level::Ok);
    checks
}

async fn status(env: &Env) -> Option<Status> {
    Daemon::connect(env).await.ok()?.status().await.ok()
}

/// Each step stands for itself: what is wrong, where, and what to type.
async fn left(env: &mut Env, checks: &[Check], status: Option<&Status>) -> Vec<String> {
    let mut steps = Vec::new();
    for (index, check) in checks.iter().enumerate() {
        let is_repeated = checks[..index].iter().any(|other| other.code == check.code);
        // The first two are said below, with the names of the computers. A
        // server has no desktop, and needs none.
        let is_skipped = matches!(
            check.code,
            Some("machine.alone" | "net.unreachable" | "desktop.no_display")
        );
        if is_skipped || (check.code.is_some() && is_repeated) {
            continue;
        }
        let known = check.code.and_then(explain::find);
        let does = match (&check.fix, known) {
            // What it could repair was refused, or failed.
            _ if check
                .repair
                .is_some_and(|repair| repair != Repair::Tailscale) =>
            {
                "Run `murmur fix` again and answer yes.".to_owned()
            }
            (Some(fix), _) => format!("What to do: {fix}"),
            (None, Some(known)) => known.steps.join(" "),
            (None, None) => String::new(),
        };
        steps.push(format!("On this computer: {}\n   {does}", check.found));
    }
    let Some(status) = status.filter(|status| status.session.is_some()) else {
        return steps;
    };
    let others = || status.machines.iter().filter(|machine| !machine.is_this);
    for machine in others().filter(|machine| !machine.online) {
        steps.push(format!(
            "On {name}: murmur cannot reach it.\n   Switch {name} on. If it is on, open a \
             terminal there and run `murmur fix`.",
            name = machine.name
        ));
    }
    if others().next().is_none() {
        steps.extend(alone(env, status).await);
    }
    let here = status.machines.iter().find(|machine| machine.is_this);
    let no_plugin = checks.iter().any(|check| check.name == "Claude Code");
    if !no_plugin && here.is_some_and(|machine| machine.agents.is_empty()) {
        steps.push(format!(
            "On this computer: no agent has joined yet.\n   Open a terminal, run `claude`, and \
             type {} in it. If Claude was open already, close it first.",
            super::join_command(status)
        ));
    }
    steps
}

/// People who run setup on two computers can end up with a session on each.
async fn alone(env: &mut Env, status: &Status) -> Vec<String> {
    let own = status.session.as_ref().map_or("", |name| name.as_str());
    let mut found = Vec::new();
    if let Ok(mut daemon) = Daemon::connect(env).await
        && let Ok(search) = session::search(env, &mut daemon).await
    {
        found = session::group(search.sessions, None);
        found.retain(|choice| {
            let is_own = |id: &[u8; 16]| status.sessions.iter().any(|own| own.id == hex(id));
            !choice.id.as_ref().is_some_and(is_own)
        });
    }
    if found.is_empty() {
        return vec![
            "On your other computer: this one is alone in its session.\n   Install murmur there, \
             open a terminal and run `murmur setup`. If it finds no session, run `murmur fix` \
             there."
                .into(),
        ];
    }
    let step = |choice: session::Choice| {
        format!(
            "Two separate sessions: this computer is alone in {own}, and there is also {}.\n   \
             They do not see each other. To bring this computer into {other}, run `murmur join \
             {other}` here and type the password of {other}. If you do not need {own} any more, \
             run `murmur --session {own} leave` after that. It deletes the history of {own} \
             here.",
            session::describe(&choice),
            other = choice.name,
        )
    };
    found.into_iter().map(step).collect()
}
