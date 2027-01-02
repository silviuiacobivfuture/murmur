//! `murmur status`: what matters now, and the command for each next step.

use murmur_client::ClientError;
use murmur_core::Label;
use murmur_proto::{PasteInfo, PasteState, Reply, Status};

use super::{
    NO_ROOM, Outcome, agents, approvals, changes, files, guide, leading, machines, overview,
    password, permits, questions, requests, rooms, setup, tasks, versions,
};
use crate::{
    CliError, Env, args,
    daemon::{Daemon, this_machine},
    error::exit,
    look::{Look, Tone},
    text::{bytes, clean, count, indent},
};

pub async fn run(env: &mut Env) -> Outcome {
    let status = Daemon::connect(env).await?.status().await?;
    if env.json {
        env.print_json(&Reply::Status(status))?;
        return Ok(exit::OK);
    }
    show(env, &status)
}

/// A terminal gets the overview. Programs that read the output keep the lines
/// they know.
fn show(env: &mut Env, status: &Status) -> Outcome {
    let look = env.look();
    let text = match (&status.room, look.width) {
        (None, _) => look.hint(NO_ROOM),
        (Some(_), Some(_)) => overview::view(&look, status),
        (Some(_), None) => view(&look, status),
    };
    env.print(&(password::news(&look, status) + &text))?;
    Ok(exit::OK)
}

/// `murmur` alone, typed by a person: how things are, or the way to begin.
pub async fn begin(env: &mut Env) -> Outcome {
    let status = async {
        let mut daemon = Daemon::connect(env).await?;
        let status = daemon.status().await?;
        Ok((daemon, status))
    };
    let status = status.await;
    let offer = match status {
        Ok((mut daemon, status)) if status.room.is_some() => {
            let code = show(env, &status)?;
            leading::tell_starts(env, &mut daemon, &status).await?;
            permits::offer(env, &mut daemon, &status).await?;
            return Ok(code);
        }
        Ok(_) => "murmur runs here, but this machine is in no room yet.",
        Err(CliError::Client(ClientError::NotRunning)) => {
            "murmur does not run here, or is not set up yet. Setup does both."
        }
        Err(error) => return Err(error),
    };
    env.note(offer);
    if !env.agree("Set up murmur now?", true, "--yes")? {
        env.note("Nothing was changed. `murmur setup` does it later, and `murmur --help` lists all commands.");
        return Ok(exit::OK);
    }
    setup::run(env, args::Setup::default()).await
}

/// The heading of the old view.
fn title(look: &Look, status: &Status) -> String {
    let room = status.room.as_ref().map_or("none", Label::as_str);
    let mut text = format!("Room {}", look.paint(Tone::Strong, room));
    let owner = status.humans.iter().find(|human| human.is_owner);
    if let Some(owner) = owner.filter(|owner| !owner.is_you) {
        let owner = owner.name.as_ref().map_or("somebody else", Label::as_str);
        text += &look.paint(Tone::Warn, &format!(" of {owner}, not yours"));
    }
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

/// The paste that is going on or was interrupted, and what to do about it.
pub fn paste_view(look: &Look, paste: &PasteInfo) -> String {
    let from = &paste.from;
    let names: Vec<_> = paste.names.iter().take(3).map(|name| clean(name)).collect();
    let more = match paste.names.len().saturating_sub(names.len()) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let what = format!("{}{more} from {from}", names.join(", "));
    let (heading, hint) = match paste.state {
        PasteState::Running => ("Pasting", String::new()),
        PasteState::Ready => (
            "? A paste was interrupted",
            "Continue it with `murmur paste --continue`, or give it up with \
             `murmur paste --forget`."
                .into(),
        ),
        PasteState::Waiting => (
            "A paste was interrupted",
            format!(
                "It can continue once {from} is online; murmur then asks you. Give it up with \
                 `murmur paste --forget`."
            ),
        ),
    };
    let mut text = look.heading(heading);
    let (percent, total) = (paste.percent(), bytes(paste.total));
    text += &format!("  {what}: {percent}% of {total}\n");
    if paste.is_old {
        text += "  You have copied something else since.\n";
    }
    if !hint.is_empty() {
        text += &look.hint(&hint);
    }
    text
}

/// Changes and tasks that need the Human's yes, one line each.
fn asked(look: &Look, status: &Status) -> String {
    let changes = status.changes.iter();
    let changes = changes.map(|change| changes::title(change, Some(status)));
    let tasks = status.tasks.iter();
    let tasks = tasks.filter_map(|task| Some(tasks::question(task, tasks::wish(task)?)));
    let lines = changes.chain(tasks);
    lines
        .map(|title| look.paint(Tone::Warn, &format!("? {title}")) + "\n")
        .collect()
}

fn view(look: &Look, status: &Status) -> String {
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
    for block in versions::blocks(look, status) {
        text += &format!("\n{block}");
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
    let asked = asked(look, status);
    if !asked.is_empty() {
        text += &format!("\n{asked}");
        text += &look.hint("Look at it with `murmur requests`. Then say yes or no.");
    }
    if !status.role_requests.is_empty() {
        text += "\n";
        for request in &status.role_requests {
            let title = format!("? {}", requests::title(request));
            text += &format!("{}\n", look.paint(Tone::Move, &title));
        }
        text += &look.hint("Look at it with `murmur requests`. Then accept or refuse it.");
    }
    if status.plane.is_some() && !status.tasks.is_empty() {
        text += &format!("\nTasks: {}\n", tasks::summary(&status.tasks));
    }
    text += "\n";
    text += &machines::view(look, status);
    if let Some(step) = guide::next(status) {
        text += &look.hint(&format!("Next step: {step}. `murmur setup` leads you."));
    } else if status.machines.len() < 2 && status.problems.is_empty() {
        text += &look.hint("Run `murmur setup` on another machine to connect it.");
    }
    text += "\n";
    text += &agents::view(look, status);
    if let Some(moving) = files::moving(look, status) {
        text += &format!("\n{moving}");
    }
    if let Some(paste) = &status.paste {
        text += &format!("\n{}", paste_view(look, paste));
    }
    if status.rooms.len() > 1 {
        text += &format!("\n{}", look.heading("Your rooms"));
        text += &rooms::view(look, status);
    }
    if let Some(address) = status.web.as_ref().or(status.roles.page_url.as_ref()) {
        text += &format!("\nWeb page: {}\n", clean(address));
    }
    text
}
