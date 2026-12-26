//! The end of setup and joining: what was achieved and what to do next.

use murmur_core::Label;
use murmur_proto::{Reply, Status};

use super::{Outcome, success};
use crate::{CliError, Env, daemon::this_machine, error::exit, look::Look};

/// Says what was achieved and what to do next.
pub fn show(env: &mut Env, status: Status) -> Outcome {
    if env.json {
        env.print_json(&Reply::Status(status))?;
        return Ok(exit::OK);
    }
    let Some(session) = &status.session else {
        return Err(CliError::UnexpectedReply);
    };
    let machine = this_machine(&status).map_or("unnamed", Label::as_str);
    let done = format!("This machine is {machine} in session {session}.");
    let mut text = success(env, &done);
    if !env.more_follows {
        text += &format!("\n\n{}", next_steps(&env.look(), Some(&status)));
    }
    env.print(&text)?;
    env.entered = Some(status);
    Ok(exit::OK)
}

/// What to type in Claude Code to join the session that is shown. The first
/// session would get the agent if no other was named.
pub fn join_command(status: &Status) -> String {
    match &status.session {
        Some(session) if status.sessions.len() > 1 => format!("/murmur in {session}"),
        _ => "/murmur".into(),
    }
}

/// The few things worth knowing after setup.
pub fn next_steps(look: &Look, status: Option<&Status>) -> String {
    let join = status.map_or_else(|| "/murmur".into(), join_command);
    let owner = status.and_then(|status| {
        let is_guest = status.humans.iter().any(|h| h.is_you && !h.is_owner);
        let owner = status.humans.iter().find(|human| human.is_owner)?;
        is_guest.then(|| super::humans::called(owner))
    });
    let mut text = look.heading("What you can do now");
    text += &look.choices(&[
        (
            &join,
            "in Claude Code: lets that session work with your other agents",
        ),
        (
            "murmur ui",
            "open murmur: conversations, approvals and settings",
        ),
        (
            "murmur status",
            "see your machines, your agents and what waits for you",
        ),
        (
            "murmur approvals",
            "answer messages between agents, which wait for your OK",
        ),
        (
            "murmur copy",
            "share what you just copied with your other machines",
        ),
        ("murmur paste", "get the newest shared clip on this machine"),
        ("murmur --help", "see everything else"),
    ]);
    text += "\n";
    if let Some(owner) = owner {
        return text
            + &look.hint(&format!(
                "This session belongs to {owner}. Only the Claude sessions where you type {join} \
                 take part in it. {owner} can put those agents into teams, and you approve what \
                 reaches them. To add another machine of yours, run `murmur invite` here and \
                 `murmur accept` there."
            ));
    }
    text += &look.hint(
        "To add another machine, install murmur there and run `murmur setup`. It finds this \
         session by itself and asks for the password. If something does not work, run \
         `murmur fix`.",
    );
    text
}
