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
        text += &format!("\n\n{}", next_steps(&env.look()));
    }
    env.print(&text)?;
    Ok(exit::OK)
}

/// The few things worth knowing after setup.
pub fn next_steps(look: &Look) -> String {
    let mut text = look.heading("What you can do now");
    text += &look.choices(&[
        (
            "/murmur",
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
    text += &look.hint(
        "To add another machine, install murmur there and run `murmur setup`. It finds this \
         session by itself and asks for the password. If something does not work, run \
         `murmur doctor`.",
    );
    text
}
