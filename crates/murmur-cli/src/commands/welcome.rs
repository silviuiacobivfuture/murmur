//! The end of setup and joining: what was achieved and what to do next.

use murmur_core::Label;
use murmur_proto::{Reply, Status};

use super::{Outcome, success};
use crate::{
    CliError, Env,
    daemon::this_machine,
    error::exit,
    look::{Look, Tone},
    text::{clean, indent},
};

/// What is on this machine besides the session, for the last page of setup.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    /// Whether Claude Code knows /murmur here.
    pub plugin: bool,
    /// The keys that open murmur, if they are set up.
    pub hotkey: Option<String>,
}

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
    if env.more_follows && env.has_plan() {
        // Said already, and again on the last page.
        env.entered = Some(status);
        return Ok(exit::OK);
    }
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
    let owner = status.and_then(foreign_owner);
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

/// The last page of setup: what there is now, and three things to do next.
pub fn last_page(look: &Look, status: &Status, extras: &Extras) -> String {
    let names = Named::new(status);
    let join = join_command(status);
    let there = |is_there: bool| match is_there {
        true => look.paint(Tone::Good, "✓"),
        false => look.paint(Tone::Quiet, "-"),
    };
    let mut rows = vec![
        (true, "Session", names.session()),
        (true, "Machine", names.machine()),
        (names.page.is_some(), "Page", names.page()),
        (
            extras.plugin,
            "Claude Code",
            match extras.plugin {
                true => format!("knows {join}"),
                false => "does not know murmur yet. `murmur plugin install` changes that".into(),
            },
        ),
    ];
    rows.push(match &extras.hotkey {
        Some(keys) => (
            true,
            "Hotkey",
            format!("{keys} opens murmur, and hides it again"),
        ),
        None => (
            false,
            "Hotkey",
            "none yet. `murmur hotkeys install` sets it up".into(),
        ),
    });
    let mut text = look.heading("murmur is ready. This is there now:");
    for (is_there, name, what) in rows {
        let body = indent(&what, 16, look.width.map(|width| width.min(WIDTH)));
        let name = look.paint(Tone::Strong, &format!("{name:<12}"));
        let body = look.commands(Tone::Plain, body.trim());
        text += &format!("{} {name}  {body}\n", there(is_there));
    }
    text += "\n";
    text += &look.heading("Three things to do next");
    let steps = [
        format!(
            "Open Claude Code and type `{join}` in it. That Claude session is then an agent, and \
             your other agents can write to it."
        ),
        names.next_machine(),
        "Type `murmur` in any terminal. It shows what is there and what waits for you. \
         `murmur ui` opens the window."
            .into(),
    ];
    for (index, step) in steps.iter().enumerate() {
        let number = look.paint(Tone::Title, &format!("{}", index + 1));
        let lines = indent(step, 3, look.width.map(|width| width.min(WIDTH)));
        let lines: Vec<_> = lines
            .lines()
            .map(|line| look.commands(Tone::Plain, line))
            .collect();
        text += &format!("{number}  {}\n", lines.join("\n").trim_start());
    }
    text += "\n";
    text + &look.hint(
        "Later, with several agents: one of them is the orchestrator, which leads the others, and \
         a team is one name for several of them. `murmur concepts` shows what is what, with your \
         own names.",
    )
}

const WIDTH: usize = 80;

/// The Human's own names, in sentences.
struct Named<'a> {
    status: &'a Status,
    page: Option<&'a str>,
}

impl<'a> Named<'a> {
    fn new(status: &'a Status) -> Self {
        let page = status.web.as_ref().or(status.roles.page_url.as_ref());
        Self {
            status,
            page: page.map(String::as_str),
        }
    }

    fn session(&self) -> String {
        let name = self.status.session.as_ref().map_or("", Label::as_str);
        match foreign_owner(self.status) {
            Some(owner) => format!("{name}, which belongs to {owner}"),
            None => format!("{name}, and it is yours"),
        }
    }

    fn machine(&self) -> String {
        let own = this_machine(self.status).map_or("unnamed", Label::as_str);
        let others = self.status.machines.iter().filter(|it| !it.is_this);
        let others: Vec<_> = others.map(|it| it.name.as_str()).collect();
        match others.as_slice() {
            [] => format!("{own}, this one. It is the only one so far"),
            others => format!("{own}, this one. Also there: {}", others.join(", ")),
        }
    }

    fn page(&self) -> String {
        let main = self.status.roles.main.as_ref();
        match (self.page, main) {
            (Some(page), Some(main)) => {
                format!("{} on {}, your main machine", clean(page), main.machine)
            }
            (Some(page), None) => clean(page),
            (None, _) => "off. `murmur web enable` shows murmur on your phone. The machine that \
                          serves it is your main machine"
                .into(),
        }
    }

    fn next_machine(&self) -> String {
        let name = self.status.session.as_ref().map_or("", Label::as_str);
        match foreign_owner(self.status) {
            Some(_) => "For another machine of yours, run `murmur invite` here and `murmur \
                        accept` there."
                .into(),
            None => format!(
                "Install murmur on your other machine. Setup finds the session {name} there. \
                 Choose Join, and type its password."
            ),
        }
    }
}

/// The owner, if that is another Human.
pub fn foreign_owner(status: &Status) -> Option<String> {
    let is_guest = status.humans.iter().any(|h| h.is_you && !h.is_owner);
    let owner = status.humans.iter().find(|human| human.is_owner)?;
    is_guest.then(|| super::humans::called(owner))
}
