//! `murmur room share`, `unshare` and `people`: access for another person.

use murmur_core::{Label, Named, check_name};
use murmur_proto::{
    Danger, GuestAct, GuestDone, Reply, Request, ShareAsk, ShareInfo, ShareLevel, ShareReply,
    Status,
};

use crate::{
    CliError, Env,
    args::Share,
    commands::{NO_ROOM, Outcome, agents::policy_name, finish},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    table::{cell, column, table},
    text::clean,
};

const NOBODY: &str = "You gave nobody access to your agents in this room, and nobody gave you any. \
                      To give it, run `murmur room share <name>`.";

pub async fn share(env: &mut Env, args: Share) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        env.print(NO_ROOM)?;
        return Ok(exit::FAILED);
    }
    let with = check_name(Named::Human, &args.person)?;
    let machines = machines(&status, &args.machines)?;
    let level = args.level.level();
    let mut trusted: Vec<Danger> = args.trust.iter().map(|word| word.danger()).collect();
    trusted.sort_unstable();
    trusted.dedup();
    if level != ShareLevel::Full && !trusted.is_empty() {
        return Err(CliError::Usage {
            message: "`--trust` is only for full access".into(),
            fix: "add `--level full`, or leave out `--trust`".into(),
        });
    }
    if !args.yes.yes {
        env.note(&meaning(&with, level, &machines, args.time.0, &trusted));
    }
    env.confirm(&format!("Give {with} this access?"), args.yes.yes)?;
    // The daemon asks for the password each time, whatever was typed here before.
    let request = Request::Share(ShareAsk::Give {
        with: with.clone(),
        level,
        machines,
        millis: args.time.0,
        trusted,
    });
    let reply = daemon.perform(env, &request).await?;
    let done = format!(
        "{with} has access now. See it with `murmur room people`. End it at any time with `murmur \
         room unshare {with}`."
    );
    finish(env, &reply, &done)
}

pub async fn unshare(env: &mut Env, person: &str) -> Outcome {
    let with = check_name(Named::Human, person)?;
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::Share(ShareAsk::End { with: with.clone() });
    let reply = daemon.perform(env, &request).await?;
    let done = format!("{with} has no access to your agents any more. They stay in the room.");
    finish(env, &reply, &done)
}

pub async fn people(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::Share(ShareAsk::Show);
    let reply = daemon.request(env, &request).await?;
    let Reply::Share(ShareReply::State { given, got, .. }) = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let text = view(&env.look(), given, got);
    env.print(&text)?;
    Ok(exit::OK)
}

/// What a guest had done, newest first.
pub async fn done(env: &mut Env, person: &str) -> Outcome {
    let by = check_name(Named::Human, person)?;
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::Share(ShareAsk::Done { by: by.clone() });
    let reply = daemon.request(env, &request).await?;
    let Reply::Share(ShareReply::Done(all)) = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    if all.is_empty() {
        env.print(&format!("{by} did nothing with your agents in this room."))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let row = |one: &GuestDone| {
        vec![
            cell(Tone::Quiet, look.time(one.at.millis)),
            one.machine.as_str().into(),
            act_words(one.act.as_ref()).into(),
        ]
    };
    let rows: Vec<_> = all.iter().map(row).collect();
    let columns = [column("TIME"), column("MACHINE"), column("WHAT").flexible()];
    env.print(&table(&look, &columns, &rows))?;
    Ok(exit::OK)
}

fn act_words(act: Option<&GuestAct>) -> String {
    let Some(act) = act else {
        return "something that only a newer murmur knows".into();
    };
    match act {
        GuestAct::Decide { allow: true, .. } => "allowed a message".into(),
        GuestAct::Decide { allow: false, .. } => "denied a message".into(),
        GuestAct::Reply { text, .. } => format!("answered a question: {}", clean(text)),
        GuestAct::Dialog { .. } => "answered what Claude asked".into(),
        GuestAct::Write { agent, text } => format!("wrote to {agent}: {}", clean(text)),
        GuestAct::Start { agent, .. } => format!("started {agent}"),
        GuestAct::Stop { agent } => format!("stopped {agent}"),
        GuestAct::Rename { agent, name } => format!("renamed {agent} to {name}"),
        GuestAct::Policy { agent, policy } => {
            format!("set the policy of {agent} to {}", policy_name(*policy))
        }
        GuestAct::Remove { agent } => format!("removed {agent}"),
        GuestAct::Run { agent, run } => {
            format!(
                "ran /{} in {agent}: {}",
                clean(&run.command),
                clean(&run.words)
            )
        }
        GuestAct::Set { agent, set } => {
            format!("set what {agent} uses: {}", clean(&set.tune.words()))
        }
    }
}

/// The named ones, or all of this Human's in the room.
fn machines(status: &Status, named: &[String]) -> Result<Vec<Label>, CliError> {
    if named.is_empty() {
        let own = status.humans.iter().find(|human| human.is_you);
        return Ok(own.map(|own| own.machines.clone()).unwrap_or_default());
    }
    let names = named.iter().map(|name| check_name(Named::Machine, name));
    Ok(names.collect::<Result<_, _>>()?)
}

pub fn level_word(level: ShareLevel) -> &'static str {
    match level {
        ShareLevel::View => "view",
        ShareLevel::Answer => "answer",
        ShareLevel::Full => "full",
    }
}

fn danger_words(danger: Danger) -> &'static str {
    match danger {
        Danger::StartUnasked => "start an agent the way it ran before",
        Danger::LooserPolicy => "let messages reach an agent with fewer questions",
        Danger::RemoveAgent => "remove an agent from the room",
    }
}

/// What the Human must know before they say yes.
fn meaning(
    with: &Label,
    level: ShareLevel,
    machines: &[Label],
    millis: Option<u64>,
    trusted: &[Danger],
) -> String {
    let names: Vec<_> = machines.iter().map(Label::as_str).collect();
    let first = format!(
        "{with} can read all messages, questions and answers of your agents on {}.",
        names.join(", ")
    );
    limits(first, level, millis, trusted)
}

pub fn limits(first: String, level: ShareLevel, millis: Option<u64>, trusted: &[Danger]) -> String {
    let mut lines = vec![first];
    lines.push(match level {
        ShareLevel::View => "They can only look. They cannot answer or write.".into(),
        ShareLevel::Answer => {
            "They can allow, deny and answer what waits for you. They cannot write to your agents."
                .into()
        }
        ShareLevel::Full => "They can answer for you, and write to your agents. Agents run \
                             commands, so your computer then does what they ask. Give this only \
                             to a person that you trust with your computer."
            .into(),
    });
    if level == ShareLevel::Full {
        let all = [
            Danger::StartUnasked,
            Danger::LooserPolicy,
            Danger::RemoveAgent,
        ];
        for danger in all {
            let words = danger_words(danger);
            lines.push(match trusted.contains(&danger) {
                true => format!("Without asking you, they can {words}."),
                false => format!("You are asked before they {words}."),
            });
        }
    }
    lines.push(match millis {
        Some(millis) => format!(
            "It ends by itself after {}.",
            crate::look::duration(millis / 1000)
        ),
        None => "It does not end by itself.".into(),
    });
    format!("\n{}\n", lines.join("\n"))
}

fn view(look: &Look, given: &[ShareInfo], got: &[ShareInfo]) -> String {
    if given.is_empty() && got.is_empty() {
        return look.commands(Tone::Plain, NOBODY);
    }
    let mut text = String::new();
    for (title, shares) in [
        ("Who has access to your agents", given),
        ("Whose agents you have access to", got),
    ] {
        if shares.is_empty() {
            continue;
        }
        let rows: Vec<_> = shares.iter().map(|share| row(look, share)).collect();
        let columns = [
            column("PERSON"),
            column("LEVEL"),
            column("MACHINES").flexible(),
            column("ENDS"),
            column("WITHOUT ASKING").optional(1),
        ];
        text += &look.heading(title);
        text += &table(look, &columns, &rows);
        text.push('\n');
    }
    if !given.is_empty() {
        text += &look.hint("`murmur room people <name>` shows what they did. `murmur room unshare <name>` ends it.");
    }
    text
}

fn row(look: &Look, share: &ShareInfo) -> Vec<crate::table::Cell> {
    let names: Vec<_> = share.machines.iter().map(Label::as_str).collect();
    let trusted = share.trusted.iter().map(|danger| match danger {
        Danger::StartUnasked => "start",
        Danger::LooserPolicy => "policy",
        Danger::RemoveAgent => "remove",
    });
    let trusted: Vec<_> = trusted.collect();
    let person = share.human.as_ref().map_or("somebody", Label::as_str);
    let tone = match share.level {
        ShareLevel::Full => Tone::Warn,
        ShareLevel::View | ShareLevel::Answer => Tone::Plain,
    };
    vec![
        cell(Tone::Strong, person),
        cell(tone, level_word(share.level)),
        names.join(", ").into(),
        match share.until {
            Some(until) if until <= look.now => cell(Tone::Quiet, "ended"),
            Some(until) => look.time(until).into(),
            None => cell(Tone::Warn, "when you end it"),
        },
        trusted.join(", ").into(),
    ]
}
