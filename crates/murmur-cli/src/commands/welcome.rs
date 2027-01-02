//! The end of setup and joining: what was achieved and what to do next.

use murmur_core::Label;
use murmur_proto::{Guide, Reply, Status};

use super::{Outcome, guide, success};
use crate::{
    CliError, Env,
    daemon::this_machine,
    error::exit,
    look::{Look, Tone},
    text::{clean, indent},
};

/// What is on this machine besides the room, for the last page of setup.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    /// Whether Claude Code knows /murmur here.
    pub plugin: bool,
    /// The keys that open murmur, if they are set up.
    pub hotkey: Option<String>,
}

/// See `Env::program`.
#[derive(Clone, Copy)]
pub struct Program {
    pub extras: fn() -> Extras,
    /// Shows the hotkeys, and asks before it sets them up.
    pub hotkeys: fn(&mut Env) -> Result<(), CliError>,
}

const MORE: &str = "`murmur setup` goes on with this list. `murmur ui` opens the window. `murmur --help` \
                    lists all commands. If something does not work, run `murmur fix`.";

/// Says what was achieved and what to do next.
pub fn show(env: &mut Env, status: Status) -> Outcome {
    if env.json {
        env.print_json(&Reply::Status(status))?;
        return Ok(exit::OK);
    }
    let Some(room) = &status.room else {
        return Err(CliError::UnexpectedReply);
    };
    let machine = this_machine(&status).map_or("unnamed", Label::as_str);
    let done = format!("This machine is {machine} in room {room}.");
    if env.more_follows && env.has_plan() {
        // Said already.
        env.entered = Some(status);
        return Ok(exit::OK);
    }
    let mut text = success(env, &done);
    if !env.more_follows {
        let look = env.look();
        text += "\n\n";
        text += &match Guide::of(&status) {
            Some(guide) => guide::view(&look, &guide) + "\n" + &look.hint(MORE),
            None => next_steps(&look, Some(&status)),
        };
    }
    env.print(&text)?;
    env.entered = Some(status);
    Ok(exit::OK)
}

/// What to type in Claude Code to join the room that is shown. The first
/// room would get the agent if no other was named.
pub fn join_command(status: &Status) -> String {
    match &status.room {
        Some(room) if status.rooms.len() > 1 => format!("/murmur in {room}"),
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
            "murmur agents start",
            "start an agent: a Claude that works with your others",
        ),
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
                "This room belongs to {owner}. Only the Claude sessions where you type {join} \
                 take part in it, and you approve what reaches them. To add another machine of yours, run `murmur invite` here and \
                 `murmur accept` there."
            ));
    }
    text += &look.hint(
        "To add another machine, install murmur there and run `murmur setup`. It finds this \
         room by itself and asks for the password. If something does not work, run \
         `murmur fix`.",
    );
    text
}

/// The last page of setup: what there is now. The list of what is left follows it.
pub fn last_page(look: &Look, status: &Status, extras: &Extras) -> String {
    let names = Named::new(status);
    let join = join_command(status);
    let there = |is_there: bool| match is_there {
        true => look.paint(Tone::Good, "✓"),
        false => look.paint(Tone::Quiet, "-"),
    };
    let mut rows = vec![
        (true, "Room", names.room()),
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
    text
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

    fn room(&self) -> String {
        let name = self.status.room.as_ref().map_or("", Label::as_str);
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
        match (self.page, self.status.page_holder()) {
            (Some(page), Some(machine)) => format!("{} on {}", clean(page), machine.name),
            (Some(page), None) => clean(page),
            (None, _) => "off. `murmur web enable` shows murmur on your phone".into(),
        }
    }
}

/// The owner, if that is another Human.
pub fn foreign_owner(status: &Status) -> Option<String> {
    let is_guest = status.humans.iter().any(|h| h.is_you && !h.is_owner);
    let owner = status.humans.iter().find(|human| human.is_owner)?;
    is_guest.then(|| super::humans::called(owner))
}
