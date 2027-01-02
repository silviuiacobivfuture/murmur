//! `murmur explain`: what every error code means and what to do. A test makes
//! sure that no code in the workspace is missing.

mod app;
mod around;
mod asks;
mod backup;
mod contexts;
mod control;
mod drive;
mod humans;
mod keys;
mod limits;
mod local;
mod login;
mod machines;
mod names;
mod nets;
mod network;
mod on_screen;
mod parts;
mod pin;
mod plane;
mod press;
mod proof;
mod roles;
mod route;
mod screens;
mod sounds;
mod ssh;
mod starting;
mod subagents;
mod tailnet;
mod update;
mod versions;
mod viewer;
mod window;

use crate::{
    CliError, Env,
    error::exit,
    help::paragraph,
    look::Tone,
    text::{indent, width},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Explanation {
    pub code: &'static str,
    pub meaning: &'static str,
    /// The first step is the most likely to help.
    pub steps: &'static [&'static str],
}

const fn entry(
    code: &'static str,
    meaning: &'static str,
    steps: &'static [&'static str],
) -> Explanation {
    Explanation {
        code,
        meaning,
        steps,
    }
}

/// Every known code, in alphabetical order.
pub fn all() -> Vec<Explanation> {
    let mut entries = [
        app::ENTRIES,
        around::ENTRIES,
        asks::ENTRIES,
        backup::ENTRIES,
        versions::ENTRIES,
        contexts::ENTRIES,
        control::ENTRIES,
        drive::ENTRIES,
        humans::ENTRIES,
        keys::ENTRIES,
        limits::ENTRIES,
        local::ENTRIES,
        login::ENTRIES,
        machines::ENTRIES,
        names::ENTRIES,
        nets::ENTRIES,
        network::ENTRIES,
        parts::ENTRIES,
        pin::ENTRIES,
        plane::ENTRIES,
        press::ENTRIES,
        proof::ENTRIES,
        route::ENTRIES,
        sounds::ENTRIES,
        ssh::ENTRIES,
        roles::ENTRIES,
        starting::ENTRIES,
        on_screen::ENTRIES,
        screens::ENTRIES,
        viewer::ENTRIES,
        window::ENTRIES,
        subagents::ENTRIES,
        tailnet::ENTRIES,
        update::ENTRIES,
    ]
    .concat();
    entries.sort_by_key(|entry| entry.code);
    entries
}

/// For the window and the page.
pub fn explained(code: &str) -> Option<murmur_proto::Explained> {
    let found = find(code)?;
    Some(murmur_proto::Explained {
        code: found.code,
        meaning: found.meaning,
        steps: found.steps,
    })
}

pub fn find(code: &str) -> Option<Explanation> {
    all().into_iter().find(|entry| entry.code == code)
}

pub fn run(env: &mut Env, code: Option<&str>) -> Result<u8, CliError> {
    let Some(typed) = code else {
        return list(env);
    };
    // People copy the whole "error[code]:" from the message.
    let code = typed.trim().trim_end_matches(':');
    let code = code.strip_prefix("error").unwrap_or(code);
    let code = code.trim_matches(['[', ']']).to_lowercase();
    let entry = find(&code).ok_or_else(|| CliError::UnknownCode(typed.into()))?;
    if env.json {
        env.print_json(&entry)?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let mut text = look.heading(entry.code);
    text += &paragraph(entry.meaning, look.width);
    text += "\nWhat to do:\n";
    for (index, step) in entry.steps.iter().enumerate() {
        let step = indent(step, 5, look.width.map(|width| width.min(80)));
        text += &format!("  {}. {}", index + 1, step.trim_start());
    }
    env.print(&text)?;
    Ok(exit::OK)
}

fn list(env: &mut Env) -> Result<u8, CliError> {
    let entries = all();
    if env.json {
        env.print_json(&entries)?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let mut text = String::new();
    let mut group = "";
    let mut line = String::new();
    for entry in &entries {
        let (prefix, _) = entry.code.split_once('.').unwrap_or((entry.code, ""));
        let full = look
            .width
            .is_some_and(|limit| width(&line) + 2 + width(entry.code) > limit);
        if prefix != group || full {
            text += &std::mem::take(&mut line);
            text += if text.is_empty() { "" } else { "\n" };
        }
        if prefix != group {
            text += &format!("{}\n", look.paint(Tone::Strong, prefix));
            group = prefix;
        }
        line += &format!("  {}", entry.code);
    }
    text += &format!("{line}\n\n");
    text += &look.hint("Run `murmur explain <code>` for one of them.");
    env.print(&text)?;
    Ok(exit::OK)
}
