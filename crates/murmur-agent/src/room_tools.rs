//! The tools for the room: how it works, and its texts and roles. What only the
//! Human can allow becomes a request that waits for them, and nothing here can
//! answer one.

use murmur_core::{Address, Label, Policy};
use murmur_proto::{
    AgentRoles, ApprovalOf, ChangeAsk, ChangeInfo, Check, ContextReply, Finisher, Language,
    MAX_WHY, NamedChange, ProjectInfo, ProjectRef, Refused, Reply, Request, RoomAsk, RoomPatch,
    RoomSettings, Sender, WorkRole, group_of, room_texts,
};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

use crate::{
    AgentError, frame, how, identity::Identity, ids, overview, room_text, text, tools::Caller,
};

/// For the names of agents that a setting does not count for, in bytes.
const NAMES: usize = 1_000;

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum RoleName {
    Worker,
    Reviewer,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RolesOf {
    /// agent@machine
    agent: String,
    /// All of its roles from now on. None: it gets no tasks
    roles: Vec<RoleName>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RoomChangeArguments {
    /// What the room is for, up to 500 characters
    #[serde(default)]
    purpose: Option<String>,
    /// How all can tell that work is finished, up to 1000 characters
    #[serde(default)]
    done: Option<String>,
    /// What to do and what not, up to 4000 characters. It waits for the Human's yes, see context_propose
    #[serde(default)]
    rules: Option<String>,
    /// The language of its tasks: ro, en, de, fr, es or it
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    roles: Vec<RolesOf>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum FinisherName {
    Reviewer,
    Human,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ApprovalName {
    Ask,
    Auto,
    Inbox,
    Block,
    /// Back to the next setting that counts
    Unset,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProgramArguments {
    /// The key of the project, such as SHOP
    project: String,
    /// One line. It checks the whole project and ends with an error if something is wrong
    command: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AskChangeArguments {
    /// Why, for the Human, who sees only this and the change
    why: String,
    /// agent@machine: whom project, include or approval is about
    #[serde(default)]
    agent: Option<String>,
    /// The one project that the agent works in from now on, by its key, such as SHOP. "none" takes it away. Only projects that the room has
    #[serde(default)]
    project: Option<String>,
    /// What happens with messages between the agents of the room. With agent: with all messages to that one
    #[serde(default)]
    approval: Option<ApprovalName>,
    /// The approval setting of the room also counts for the agent, which came later
    #[serde(default)]
    include: bool,
    /// Turns tasks on or off
    #[serde(default)]
    tasks: Option<bool>,
    /// Who finishes a task that was reviewed
    #[serde(default)]
    finisher: Option<FinisherName>,
    /// Whether the lead may begin tasks that other people wrote, without asking the Human
    #[serde(default)]
    lead_begins: Option<bool>,
    /// The command that agents run before they finish a task of a project, such as scripts/check.sh
    #[serde(default)]
    program: Option<ProgramArguments>,
}

/// A project of the room, by its key or as the name of its group.
pub(crate) fn find_project<'a>(
    settings: &'a RoomSettings,
    typed: &str,
) -> Result<&'a ProjectInfo, AgentError> {
    let key = typed.trim().trim_start_matches('@');
    let mut projects = settings.projects.iter();
    let found = projects.find(|one| one.key.eq_ignore_ascii_case(key));
    found.ok_or_else(|| Refused::PlaneProject(text::line(key, 40)).into())
}

fn agent(typed: &str) -> Result<Address, AgentError> {
    Ok(typed.trim().parse()?)
}

fn language(typed: &str) -> Result<Language, AgentError> {
    let typed = typed.trim().to_lowercase();
    let mut all = Language::ALL.into_iter();
    all.find(|one| one.code() == typed).ok_or_else(|| {
        let codes = Language::ALL.map(Language::code).join(", ");
        AgentError::Arguments(format!("the language has to be one of {codes}"))
    })
}

fn patch(asked: RoomChangeArguments) -> Result<RoomPatch<Address>, AgentError> {
    let role = |one: &RoleName| match one {
        RoleName::Worker => WorkRole::Worker,
        RoleName::Reviewer => WorkRole::Reviewer,
    };
    let roles = asked.roles.iter().map(|one| {
        Ok(AgentRoles {
            agent: agent(&one.agent)?,
            roles: one.roles.iter().map(role).collect(),
        })
    });
    let patch = RoomPatch {
        roles: roles.collect::<Result<_, AgentError>>()?,
        language: asked.language.as_deref().map(language).transpose()?,
        purpose: asked.purpose,
        done: asked.done,
        rules: asked.rules,
        over: None,
        from: None,
    };
    patch.check()?;
    match patch == RoomPatch::default() {
        true => Err(AgentError::Arguments("nothing is to change".into())),
        false => Ok(patch),
    }
}

/// The one change that is asked for. One at a time, so that the Human can answer each.
fn change(asked: &AskChangeArguments, settings: &RoomSettings) -> Result<NamedChange, AgentError> {
    let wrong = |what: &str| Err(AgentError::Arguments(what.into()));
    let about = asked.agent.as_deref().map(agent).transpose()?;
    let named = || {
        about.clone().ok_or_else(|| {
            AgentError::Arguments("agent is missing: it says whom the change is about".into())
        })
    };
    let mut all = Vec::new();
    if let Some(typed) = asked.project.as_deref().map(str::trim) {
        let project = match typed.eq_ignore_ascii_case("none") {
            true => None,
            false => {
                let found = find_project(settings, typed)?;
                Some(ProjectRef {
                    id: found.id.clone(),
                    key: found.key.clone(),
                    review: found.review.clone().map(murmur_proto::PlaneId),
                })
            }
        };
        all.push(NamedChange::Work {
            agent: named()?,
            project,
        });
    }
    if asked.include {
        all.push(NamedChange::Include {
            agent: named()?,
            // The daemon knows them.
            settings: Vec::new(),
        });
    }
    if let Some(approval) = asked.approval {
        all.push(NamedChange::Approval {
            of: about.clone().map_or(ApprovalOf::Room, ApprovalOf::Agent),
            policy: match approval {
                ApprovalName::Ask => Some(Policy::Ask),
                ApprovalName::Auto => Some(Policy::Auto),
                ApprovalName::Inbox => Some(Policy::Inbox),
                ApprovalName::Block => Some(Policy::Block),
                ApprovalName::Unset => None,
            },
        });
    }
    let has_agent = !all.is_empty();
    if let Some(on) = asked.tasks {
        all.push(NamedChange::RoomTasks { on });
    }
    if let Some(finisher) = asked.finisher {
        let finisher = match finisher {
            FinisherName::Reviewer => Finisher::Reviewer,
            FinisherName::Human => Finisher::Human,
        };
        all.push(NamedChange::RoomFinisher { finisher });
    }
    if let Some(program) = &asked.program {
        let found = find_project(settings, &program.project)?;
        all.push(NamedChange::Program {
            project: found.id.clone(),
            key: found.key.clone(),
            command: Some(program.command.clone()),
        });
    }
    if let Some(allowed) = asked.lead_begins {
        all.push(NamedChange::RoomLeadBegins { allowed });
    }
    match all.pop() {
        None => wrong("nothing is to change"),
        Some(_) if !all.is_empty() => wrong("ask for one change at a time"),
        Some(_) if about.is_some() && !has_agent => {
            wrong("agent goes only with project, include or approval")
        }
        Some(change) => Ok(change),
    }
}

impl Caller<'_> {
    pub(crate) async fn room(&mut self) -> Result<String, AgentError> {
        let me = self.identify().await?;
        Ok(whole(&me, frame::TOOL_BUDGET))
    }

    pub(crate) async fn room_change(
        &mut self,
        asked: RoomChangeArguments,
    ) -> Result<String, AgentError> {
        let patch = patch(asked)?;
        let from = Sender::Agent(self.identify().await?.address.agent);
        let request = Request::Room(RoomAsk::Change { from, patch });
        match self.client.request(&request).await? {
            Reply::Done => Ok("Changed. The Human sees that it was you.\n".into()),
            Reply::Context(ContextReply::Waits { .. }) => Ok(format!(
                "Changed, all but the rules. The Human sees that it was you. About the rules: {}",
                how::WAITS
            )),
            _ => Err(AgentError::UnexpectedReply),
        }
    }

    pub(crate) async fn ask_change(
        &mut self,
        asked: AskChangeArguments,
    ) -> Result<String, AgentError> {
        let why = asked.why.trim().to_owned();
        if why.is_empty() || why.chars().count() > MAX_WHY {
            return Err(AgentError::Arguments(format!(
                "why has to say in 1 to {MAX_WHY} characters what the change is good for"
            )));
        }
        let me = self.identify().await?;
        let request = Request::Change(ChangeAsk::Ask {
            change: change(&asked, &me.status.settings)?,
            from: Sender::Agent(me.address.agent),
            why,
        });
        match self.client.request(&request).await? {
            Reply::ChangeWaits { change } => Ok(format!(
                "Asked, id {}. Nothing has changed yet: {}",
                ids::short(change.id),
                waits(&change)
            )),
            Reply::Done => Ok("Changed. It did not need the Human's yes.\n".into()),
            _ => Err(AgentError::UnexpectedReply),
        }
    }
}

/// What to know about a request that waits.
pub(crate) fn waits(change: &ChangeInfo) -> String {
    let mut out = String::from(
        "the Human decides in murmur. Do not ask again, and go on with what does not depend on \
         it.\n",
    );
    if let Some(blocked) = &change.blocked {
        let (what, fix) = (&blocked.message, &blocked.fix);
        out += &format!("The Human cannot allow it yet: {what}. {fix}\n");
    }
    out
}

pub(crate) fn approval(policy: Policy) -> &'static str {
    match policy {
        Policy::Ask => "ask",
        Policy::Auto => "auto",
        Policy::Inbox => "inbox",
        Policy::Block => "block",
    }
}

/// Everything about the room that an agent may know, in about `max` bytes.
fn whole(me: &Identity, max: usize) -> String {
    let (status, settings) = (&me.status, &me.status.settings);
    let room = status.room.as_ref().map_or("", Label::as_str);
    let mut out = match room_text::lacks(settings) {
        None => format!("Room {room}, ready for work\n"),
        Some(lacks) => format!("Room {room}, not ready: it has {lacks}\n"),
    };
    out += &match &status.lead {
        Some(lead) => format!("Lead: {lead}\n"),
        None => {
            "Lead: none. murmur gives the lead to another agent, or the Human chooses one\n".into()
        }
    };
    out += "Agents\n";
    for one in &settings.agents {
        let you = if one.agent == me.address {
            " (you)"
        } else {
            ""
        };
        out += &format!("  {}{you}: {}\n", one.agent, overview::part(one));
    }
    if let Some(policy) = settings.approval {
        out += &format!(
            "Approval of messages between its agents: {}\n",
            approval(policy)
        );
        let others = settings.agents.iter().filter(|one| !one.counts);
        let others = overview::names(others.map(|one| one.agent.to_string()), NAMES);
        if !others.is_empty() {
            out += &format!("  It does not count yet for {others}\n");
        }
    }
    out += "Projects\n";
    for one in &settings.projects {
        let (key, name) = (frame::key(&one.key), text::quoted(&one.name, 60));
        let group = group_of(&key);
        out += &format!(
            "  {key} {name}, open tasks: {}, group @{group}, checks: {}\n",
            one.open,
            one.level.preset.word()
        );
        let rules = settings.rules_of(&one.key);
        if let Some(way) = rules.way_for_agents() {
            out += &format!("    {way}\n");
        }
        for lack in one.plane_lacks() {
            out += &format!("    {lack}\n");
        }
        let runs = rules.has(Check::Program);
        if let Some(program) = one.program.as_ref().filter(|_| runs) {
            out += &format!(
                "    run before you finish a task of it: {}\n",
                text::quoted(program, murmur_proto::MAX_PROGRAM)
            );
        }
    }
    if settings.projects.is_empty() {
        out += "  none, since no agent has one\n";
    }
    out += &match settings.tasks {
        true => format!(
            "Tasks: on, written in {}, finished by {}\n",
            settings.language.name(),
            room_text::finisher(settings, None)
        ),
        false => "Tasks: off\n".into(),
    };
    if settings.tasks && settings.has_checks() {
        out += &format!("{}\n", murmur_proto::plane_for_agents());
    }
    let owner = status.humans.iter().find(|human| human.is_owner);
    let is_foreign = owner.is_some_and(|owner| !owner.is_you);
    let max = max.saturating_sub(out.len());
    match room_texts(status.room.as_ref(), is_foreign, settings, max) {
        Some(texts) => out + &texts,
        None => out + "It has no purpose, \"done means\" or rules yet.\n",
    }
}
