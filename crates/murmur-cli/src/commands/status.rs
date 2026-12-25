//! `murmur status`: what matters now, and the command for each next step.

use murmur_core::Label;
use murmur_proto::{Reply, Status};

use super::{NO_SESSION, Outcome, agents, approvals, files, machines, questions};
use crate::{
    Env,
    daemon::{Daemon, this_machine},
    error::exit,
    look::{Look, Tone},
    text::{clean, count, indent},
};

pub async fn run(env: &mut Env) -> Outcome {
    let status = Daemon::connect(env).await?.status().await?;
    if env.json {
        env.print_json(&Reply::Status(status))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = if status.session.is_none() {
        look.hint(NO_SESSION)
    } else {
        view(&look, &status)
    };
    env.print(&text)?;
    Ok(exit::OK)
}

/// The heading of the status and live views.
pub fn title(look: &Look, status: &Status) -> String {
    let session = status.session.as_ref().map_or("none", Label::as_str);
    let mut text = format!("Session {}", look.paint(Tone::Strong, session));
    if let Some(machine) = this_machine(status) {
        text += &format!(
            ", this machine is {}",
            look.paint(Tone::Strong, machine.as_str())
        );
    }
    if let Some(net) = &status.net {
        text += &format!(", on the net {}", look.paint(Tone::Strong, net.as_str()));
    }
    text + "\n"
}

pub fn view(look: &Look, status: &Status) -> String {
    let mut text = title(look, status);
    for problem in &status.problems {
        let line = |name: &str, text: &str| {
            let text = indent(&clean(text), 7, look.width);
            format!("  {} {}", look.paint(Tone::Quiet, name), text.trim_start())
        };
        let what = look.paint(Tone::Bad, &format!("! {}", clean(&problem.message)));
        text += &format!("\n{what}\n");
        text += &line("why:", &problem.why);
        text += &line("fix:", &problem.fix);
    }
    if !status.approvals.is_empty() {
        let waiting = count(status.approvals.len(), "message needs", "messages need");
        text += &format!("\n{}", look.heading(&format!("? {waiting} your approval")));
        text += &approvals::view(look, &status.approvals);
    }
    if !status.questions.is_empty() {
        let open = count(status.questions.len(), "question", "questions");
        text += &format!("\n{}", look.heading(&format!("? {open} for you")));
        text += &questions::view(look, &status.questions);
    }
    text += "\n";
    text += &machines::view(look, status);
    if status.machines.len() < 2 && status.problems.is_empty() {
        text += &look.hint("Run `murmur setup` on another machine to connect it.");
    }
    text += "\n";
    text += &agents::view(look, status);
    let moving: Vec<_> = status
        .transfers
        .iter()
        .filter(|transfer| transfer.done < transfer.total || transfer.failed)
        .cloned()
        .collect();
    if !moving.is_empty() {
        text += "\n";
        text += &files::transfer_view(look, &moving);
    }
    if let Some(address) = &status.web {
        text += &format!("\nWeb page: {}\n", clean(address));
    }
    text
}
