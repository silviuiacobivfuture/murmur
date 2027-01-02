//! `murmur agents memory`, the files with instructions of an agent, and its skills.

use murmur_core::Address;
use murmur_proto::{
    ClaudeChange, CommandSource, DriveAsk, DriveReply, MEMORY_NOTE, MemoryFile, MemoryInfo, Secret,
};

use super::{Outcome, drive, servers};
use crate::{
    CliError, Env,
    args::{FileWord, Memory, Skills},
    daemon::Daemon,
    editor::{self, Draft},
    error::exit,
    look::{Look, Tone},
    table::{cell, column, table},
    text::{clean, clean_lines},
};

pub async fn run(env: &mut Env, daemon: &mut Daemon, args: Memory) -> Outcome {
    drive::by_hand(env)?;
    let agent: Address = args.agent.parse()?;
    let Some(file) = args.which.map(FileWord::file) else {
        return show(env, daemon, &agent).await;
    };
    let ask = DriveAsk::Memory {
        agent: agent.clone(),
        file,
    };
    let reply = drive::ask(env, daemon, ask).await?;
    let DriveReply::Memory { text, mark, path } = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    let (new, draft) = match &args.file {
        Some(path) => (editor::whole(&env.absolute(path))?, None),
        None if args.edit => {
            if !env.can_ask() {
                return Err(CliError::NeedsInput {
                    what: "an editor",
                    flag: "--file PATH",
                });
            }
            let draft = Draft::write(env, text)?;
            (draft.whole()?, Some(draft))
        }
        None => {
            if env.json {
                env.print_json(&reply)?;
                return Ok(exit::OK);
            }
            env.note(&clean(path));
            match mark {
                Some(_) => env.print(&format!("{}\n", clean_lines(text.trim_end())))?,
                None => env.note("There is no such file yet. With --edit you make it."),
            }
            return Ok(exit::OK);
        }
    };
    if new == *text {
        env.note("Nothing changed.");
        return Ok(exit::OK);
    }
    let change = ClaudeChange::PutMemory {
        file,
        text: Secret(new),
        over: mark.clone(),
    };
    let done = servers::change(env, daemon, &agent, change, args.yes).await;
    match (done, draft) {
        (Err(error), Some(draft)) => Err(draft.lost(env, error)),
        (done, _) => done,
    }
}

pub(super) async fn show(env: &mut Env, daemon: &mut Daemon, agent: &Address) -> Outcome {
    let found = servers::look(env, daemon, agent).await?;
    if env.json {
        env.print_json(&found.memory)?;
        return Ok(exit::OK);
    }
    env.note(MEMORY_NOTE);
    let look = env.look();
    let text = list(&look, &found.memory);
    let hint = look.hint(&format!(
        "`murmur agents memory {agent} project --edit` changes one."
    ));
    env.print(&(text + &hint))?;
    Ok(exit::OK)
}

fn list(look: &Look, all: &[MemoryInfo]) -> String {
    let row = |one: &MemoryInfo| {
        let (tone, size) = match one.bytes {
            Some(bytes) => (Tone::Good, format!("{bytes} bytes")),
            None => (Tone::Quiet, "not there".to_owned()),
        };
        vec![
            cell(Tone::Strong, one.file.word()),
            cell(tone, size),
            about(one.file).into(),
            cell(Tone::Quiet, clean(&one.path)),
        ]
    };
    let columns = [
        column("FILE"),
        column("SIZE"),
        column("WHAT").flexible(),
        column("WHERE").flexible().optional(1),
    ];
    table(look, &columns, &all.iter().map(row).collect::<Vec<_>>())
}

fn about(file: MemoryFile) -> String {
    format!("{}. {}", file.title(), file.about())
}

pub async fn skills(env: &mut Env, daemon: &mut Daemon, args: Skills) -> Outcome {
    drive::by_hand(env)?;
    let agent: Address = args.agent.parse()?;
    list_skills(env, daemon, &agent, args.part.as_deref()).await
}

/// All that is not of Claude Code itself.
pub(super) async fn list_skills(
    env: &mut Env,
    daemon: &mut Daemon,
    agent: &Address,
    part: Option<&str>,
) -> Outcome {
    let mut state = drive::look(env, daemon, agent).await?;
    let part = part
        .unwrap_or_default()
        .trim_start_matches('/')
        .to_lowercase();
    state.commands.retain(|one| {
        let fits = [&one.name, &one.about].map(|text| text.to_lowercase().contains(&part));
        one.source != CommandSource::BuiltIn && fits.contains(&true)
    });
    if env.json {
        env.print_json(&state.commands)?;
        return Ok(exit::OK);
    }
    if let Some(problem) = &state.problem {
        env.warn(problem);
    }
    if state.commands.is_empty() {
        env.print("No skill fits.\n")?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let hint = format!("`murmur agents run {agent} /NAME` runs one.");
    env.print(&(drive::list(&look, &state.commands) + &look.hint(&hint)))?;
    Ok(exit::OK)
}
