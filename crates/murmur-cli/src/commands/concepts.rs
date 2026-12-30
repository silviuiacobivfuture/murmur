//! `murmur concepts`: what is what, and how it belongs together, with the
//! Human's own names. Before setup it works with made-up ones.

use murmur_core::Label;
use murmur_proto::{MachineInfo, Status};
use serde::Serialize;

use super::{Outcome, agents::is_lead, overview::Line, rooms::agents_in, welcome::foreign_owner};
use crate::{
    CliError, Env,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::{clean, wrap},
};

/// Longer lines are hard to read.
const WIDEST: usize = 100;
const NAMES: usize = 15;

#[derive(Serialize)]
struct Concept {
    name: &'static str,
    about: &'static str,
    /// The Human's own ones. Empty if there are none.
    yours: Vec<String>,
    #[serde(skip)]
    tone: Tone,
}

pub async fn run(env: &mut Env) -> Outcome {
    let status = async { Daemon::connect(env).await?.status().await }.await;
    let status = match status {
        Ok(status) => status,
        Err(CliError::Client(murmur_client::ClientError::NotRunning)) => Status::default(),
        Err(error) => return Err(error),
    };
    let concepts = concepts(&status);
    if env.json {
        env.print_json(&serde_json::json!({ "concepts": concepts }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = view(&look, &status, &concepts);
    env.print(&text)?;
    Ok(exit::OK)
}

fn concepts(status: &Status) -> Vec<Concept> {
    let concept = |name, tone, about, yours| Concept {
        name,
        about,
        yours,
        tone,
    };
    let names = |own: bool| {
        let machines = status.machines.iter();
        let machines = machines.filter(move |machine| machine.is_foreign != own);
        machines.map(|machine| machine.name.to_string()).collect()
    };
    let agents = status.machines.iter().filter(|machine| !machine.is_foreign);
    let agents = agents
        .flat_map(|it| {
            it.agents
                .iter()
                .map(move |a| format!("{}@{}", a.name, it.name))
        })
        .collect();
    let main = status.roles.main.as_ref();
    let page = status.web.as_ref().or(status.roles.page_url.as_ref());
    let one = |name: Option<String>| name.into_iter().collect::<Vec<_>>();
    let rooms: Vec<_> = match status.rooms.as_slice() {
        [] => one(status.room.as_ref().map(Label::to_string)),
        rooms => rooms.iter().map(|it| it.name.to_string()).collect(),
    };
    let others = status.humans.iter().filter(|human| !human.is_you);
    let is_set = status.room.is_some();
    vec![
        concept(
            "Human",
            Tone::Title,
            "You. You own machines and rooms, and only you approve something. Other people can \
             be invited, and then decide about their own agents.",
            others
                .filter_map(|it| it.name.as_ref())
                .map(|name| format!("with you: {name}"))
                .collect(),
        ),
        concept(
            "Room",
            Tone::Title,
            "The private group of your machines and agents, with its own password, history and \
             rules. You can have several, and they do not see each other.",
            rooms,
        ),
        concept(
            "Machine",
            Tone::Strong,
            "A computer that joined a room with its password. murmur runs there in the \
             background.",
            names(true),
        ),
        concept(
            "Main machine",
            Tone::Title,
            "The one of your machines that serves the page. If it is gone, another one stands in.",
            one(main.map(|main| main.machine.to_string())),
        ),
        concept(
            "Page",
            Tone::Code,
            "murmur in a browser and on your phone. It shows the same as the window of \
             `murmur ui`.",
            one(page.map(|page| clean(page))),
        ),
        concept(
            "Agent",
            Tone::Agent,
            "A Claude Code session in which you typed /murmur. It is called name@machine, and is \
             in one room.",
            agents,
        ),
        concept(
            "Lead",
            Tone::Lead,
            "The one agent of a room that coordinates the others. It splits a task, checks the parts \
             and reports to you. It cannot approve anything.",
            one(status.lead.as_ref().map(ToString::to_string)),
        ),
        concept(
            "Project",
            Tone::Strong,
            "What an agent works on, kept in Plane. Each agent has one at most. A message to \
             @shop goes to all agents of the project SHOP, and one to @all to everybody.",
            projects(status).map(|(key, _)| key).collect(),
        ),
        concept(
            "Approval",
            Tone::Warn,
            "Your yes or no to a message between agents. `murmur policy` chooses where murmur \
             asks you.",
            Vec::new(),
        ),
        concept(
            "PIN",
            Tone::Strong,
            "A few characters that only you know. With it, a program that runs as you cannot \
             simply approve something in your place.",
            one(is_set.then(|| if status.pin_set { "set" } else { "not set" }.into())),
        ),
    ]
}

fn view(look: &Look, status: &Status, concepts: &[Concept]) -> String {
    let space = look.width.unwrap_or(WIDEST).clamp(20, WIDEST);
    let mut text = look.heading("How it belongs together");
    text += &match status.room {
        Some(_) => tree(look, status, space),
        None => example(look, space),
    };
    text += &format!("\n{}", look.heading("What is what"));
    for concept in concepts {
        // Beside the name where there is room, else below it.
        let by = if space >= 56 { NAMES } else { 2 };
        let name = look.paint(concept.tone, concept.name);
        let mut lines = wrap(concept.about, Some(space - by));
        let own = concept.yours.join(", ");
        let count = lines.len();
        if !own.is_empty() {
            lines.extend(wrap(&format!("Yours: {own}"), Some(space - by)));
        }
        let mut head = name;
        if by == NAMES {
            head += &" ".repeat(NAMES - concept.name.len());
        } else {
            head += "\n  ";
        }
        for (index, line) in lines.iter().enumerate() {
            let tone = if index < count {
                Tone::Plain
            } else {
                concept.tone
            };
            let start = if index == 0 {
                head.clone()
            } else {
                " ".repeat(by)
            };
            text += &format!("{start}{}\n", look.commands(tone, line));
        }
    }
    text += "\n";
    text + &look.hint(
        "How things are now: `murmur status`. The whole guide: `murmur docs`. With several \
         agents: `murmur docs lead`.",
    )
}

/// Lines of a tree, with what each thing is.
struct Tree<'a> {
    look: &'a Look,
    space: usize,
    text: String,
}

impl Tree<'_> {
    fn add(&mut self, branch: &str, kind: &str, (tone, name): (Tone, &str), more: &str) {
        let line = Line::new(self.look, self.space)
            .put(Tone::Quiet, branch)
            .put(Tone::Quiet, kind)
            .put(tone, &format!(" {name}"))
            .put(Tone::Quiet, more);
        self.text += &format!("{}\n", line.end());
    }
}

fn tree(look: &Look, status: &Status, space: usize) -> String {
    let mut tree = Tree {
        look,
        space,
        text: String::new(),
    };
    let room = status.room.as_ref().map_or("", Label::as_str);
    match foreign_owner(status) {
        Some(owner) => tree.add("", "Human", (Tone::Guest, &owner), "  owns the room"),
        None => tree.add("", "Human", (Tone::Title, "you"), "  own the room"),
    }
    tree.add("└─ ", "Room", (Tone::Title, room), "");
    let count = status.machines.len() + status.settings.projects.len();
    let branch = |index: usize| {
        if index + 1 == count {
            "   └─ "
        } else {
            "   ├─ "
        }
    };
    for (index, machine) in status.machines.iter().enumerate() {
        let tone = if machine.is_foreign {
            Tone::Guest
        } else {
            Tone::Strong
        };
        let more = about(status, machine);
        tree.add(
            branch(index),
            "Machine",
            (tone, machine.name.as_str()),
            &more,
        );
        let start = if index + 1 == count {
            "      "
        } else {
            "   │  "
        };
        for (place, agent) in machine.agents.iter().enumerate() {
            let end = if place + 1 == machine.agents.len() {
                "└─ "
            } else {
                "├─ "
            };
            let (tone, more) = match is_lead(status, machine, agent) {
                true => (Tone::Lead, "  the lead of this room"),
                false if machine.is_foreign => (Tone::Guest, ""),
                false => (Tone::Agent, ""),
            };
            let name = format!("{}@{}", agent.name, machine.name);
            tree.add(&format!("{start}{end}"), "Agent", (tone, &name), more);
        }
    }
    for (index, (key, agents)) in projects(status).enumerate() {
        let more = format!("  has {}", agents.join(", "));
        let branch = branch(status.machines.len() + index);
        tree.add(branch, "Project", (Tone::Strong, &key), &more);
    }
    tree.text
}

/// The key of each project, and who works in it.
fn projects(status: &Status) -> impl Iterator<Item = (String, Vec<String>)> {
    status.settings.projects.iter().map(|one| {
        let agents = agents_in(status, &one.key);
        let agents = agents.map(|one| one.agent.to_string()).collect();
        (clean(&one.key), agents)
    })
}

/// What is special about a machine.
fn about(status: &Status, machine: &MachineInfo) -> String {
    let main = status.roles.main.as_ref();
    let mut words = Vec::new();
    if machine.is_this {
        words.push("this one".to_owned());
    }
    if main.is_some_and(|main| main.machine == machine.name) {
        words.push("the main machine".into());
    }
    if machine.is_foreign {
        let owner = machine.human.as_ref();
        words.push(format!(
            "belongs to {}",
            owner.map_or("somebody else", Label::as_str)
        ));
    }
    if !machine.online && !machine.is_this {
        words.push("offline now".into());
    }
    match words.is_empty() {
        true => String::new(),
        false => format!("  {}", words.join(", ")),
    }
}

fn example(look: &Look, space: usize) -> String {
    let mut tree = Tree {
        look,
        space,
        text: String::new(),
    };
    tree.add("", "Human", (Tone::Title, "you"), "  own the room");
    tree.add("└─ ", "Room", (Tone::Title, "home"), "");
    let main = "  the main machine";
    tree.add("   ├─ ", "Machine", (Tone::Strong, "desk"), main);
    let leads = "  the lead of this room";
    tree.add("   │  └─ ", "Agent", (Tone::Lead, "api@desk"), leads);
    tree.add("   ├─ ", "Machine", (Tone::Strong, "laptop"), "");
    tree.add("   │  └─ ", "Agent", (Tone::Agent, "web@laptop"), "");
    let agents = "  has web@laptop";
    tree.add("   └─ ", "Project", (Tone::Strong, "SHOP"), agents);
    let note = "\nThis is an example. After `murmur setup` your own names are here.";
    tree.text + &look.hint(note)
}
