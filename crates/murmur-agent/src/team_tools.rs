//! The tools for teams: reading one, and changing it. What only the Human can
//! allow becomes a request that waits for them, and nothing here can answer one.

use murmur_core::{Address, Label, Policy};
use murmur_proto::{
    ApprovalOf, ChangeAsk, ChangeInfo, Finisher, Language, MAX_OPEN_CHANGES, MAX_WHY, MemberRoles,
    NamedChange, Refused, Reply, Request, Sender, Status, TeamAsk, TeamInfo, TeamPatch, TeamRole,
    team_name,
};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

use crate::{AgentError, frame, identity::Identity, ids, team_text, text, tools::Caller};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TeamArguments {
    /// Its name, such as shop. Leave it out for all of your teams
    #[serde(default)]
    team: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum RoleName {
    Worker,
    Reviewer,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum FinisherName {
    Reviewer,
    Human,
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
pub(crate) struct TeamChangeArguments {
    /// Its name. A new name makes a new team
    team: String,
    /// Why, for the Human, who sees only this and the change
    why: String,
    /// What the team is for, up to 500 characters
    #[serde(default)]
    purpose: Option<String>,
    /// How all can tell that work is finished, up to 1000 characters
    #[serde(default)]
    done: Option<String>,
    /// What to do and what not, up to 4000 characters
    #[serde(default)]
    rules: Option<String>,
    /// The language of its tasks: ro, en, de, fr, es or it
    #[serde(default)]
    language: Option<String>,
    /// Its new name
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    roles: Vec<RolesOf>,
    /// Ends the team with all of its settings
    #[serde(default)]
    delete: bool,
    /// Agents to take in, as agent@machine
    #[serde(default)]
    add: Vec<String>,
    /// Agents to take out
    #[serde(default)]
    remove: Vec<String>,
    /// What happens with messages between members: ask, auto, inbox, block, or unset
    #[serde(default)]
    approval: Option<String>,
    /// The approval is only for this member, as agent@machine
    #[serde(default)]
    approval_for: Option<String>,
    /// Turns tasks on or off
    #[serde(default)]
    tasks: Option<bool>,
    /// Who finishes a task that was reviewed
    #[serde(default)]
    finisher: Option<FinisherName>,
    /// Whether the lead may begin tasks that other people wrote, without asking the Human
    #[serde(default)]
    lead_begins: Option<bool>,
}

pub(crate) fn find_team<'a>(status: &'a Status, typed: &str) -> Result<&'a TeamInfo, AgentError> {
    let name = team_name(typed.trim())?;
    let found = status.teams.iter().find(|team| team.name == name);
    found.ok_or_else(|| {
        let names = status.teams.iter().map(|team| format!("@{}", team.name));
        let known = crate::overview::names(names, 500);
        AgentError::Arguments(match known.is_empty() {
            true => format!("there is no team @{name}, nor any other"),
            false => format!("there is no team @{name}. There are: {known}"),
        })
    })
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

/// The free fields. `None` if none of them is to change.
fn patch(asked: &TeamChangeArguments) -> Result<Option<TeamPatch<Address>>, AgentError> {
    let role = |one: &RoleName| match one {
        RoleName::Worker => TeamRole::Worker,
        RoleName::Reviewer => TeamRole::Reviewer,
    };
    let roles = asked.roles.iter().map(|one| {
        Ok(MemberRoles {
            agent: agent(&one.agent)?,
            roles: one.roles.iter().map(role).collect(),
        })
    });
    let patch = TeamPatch {
        purpose: asked.purpose.clone(),
        done: asked.done.clone(),
        rules: asked.rules.clone(),
        language: asked.language.as_deref().map(language).transpose()?,
        roles: roles.collect::<Result<_, AgentError>>()?,
        name: asked.name.as_deref().map(team_name).transpose()?,
        deleted: asked.delete,
    };
    patch.check()?;
    Ok((patch != TeamPatch::default()).then_some(patch))
}

/// What the Human may have to allow, one request for each.
fn changes(asked: &TeamChangeArguments, team: &Label) -> Result<Vec<NamedChange>, AgentError> {
    let mut all = Vec::new();
    for (names, member) in [(&asked.add, true), (&asked.remove, false)] {
        for name in names {
            all.push(NamedChange::Member {
                team: team.clone(),
                agent: agent(name)?,
                member,
                // The daemon finds them, and shows them to the Human.
                settings: Vec::new(),
            });
        }
    }
    let team = || team.clone();
    if let Some(typed) = &asked.approval {
        let policy = match typed.trim() {
            "unset" => None,
            typed => Some(typed.parse::<Policy>()?),
        };
        let of = match &asked.approval_for {
            Some(name) => ApprovalOf::Member {
                team: team(),
                agent: agent(name)?,
            },
            None => ApprovalOf::Team(team()),
        };
        all.push(NamedChange::Approval { of, policy });
    } else if asked.approval_for.is_some() {
        return Err(AgentError::Arguments(
            "approval_for names a member, but approval is missing".into(),
        ));
    }
    if let Some(on) = asked.tasks {
        all.push(NamedChange::Tasks { team: team(), on });
    }
    if let Some(finisher) = asked.finisher {
        let finisher = match finisher {
            FinisherName::Reviewer => Finisher::Reviewer,
            FinisherName::Human => Finisher::Human,
        };
        all.push(NamedChange::Finisher {
            team: team(),
            finisher,
        });
    }
    if let Some(allowed) = asked.lead_begins {
        all.push(NamedChange::LeadBegins {
            team: team(),
            allowed,
        });
    }
    if all.len() > MAX_OPEN_CHANGES {
        return Err(AgentError::Refused(Refused::ChangesFull(MAX_OPEN_CHANGES)));
    }
    Ok(all)
}

impl Caller<'_> {
    pub(crate) async fn team(&mut self, asked: TeamArguments) -> Result<String, AgentError> {
        let me = self.identify().await?;
        let shown = match &asked.team {
            Some(typed) => vec![find_team(&me.status, typed)?],
            None => {
                let is_own = |team: &&TeamInfo| team.members.contains(&me.address);
                me.status.teams.iter().filter(is_own).collect()
            }
        };
        if shown.is_empty() {
            return Ok("You are in no team. The tool `status` shows those of the room.\n".into());
        }
        let max = frame::TOOL_BUDGET / shown.len();
        let all = shown.iter().map(|team| whole(&me, team, max));
        Ok(all.collect())
    }

    pub(crate) async fn team_change(
        &mut self,
        asked: TeamChangeArguments,
    ) -> Result<String, AgentError> {
        let team = team_name(asked.team.trim())?;
        let why = asked.why.trim().to_owned();
        if why.is_empty() || why.chars().count() > MAX_WHY {
            return Err(AgentError::Arguments(format!(
                "why has to say in 1 to {MAX_WHY} characters what the change is good for"
            )));
        }
        // All of it is read before anything is asked for.
        let (patch, changes) = (patch(&asked)?, changes(&asked, &team)?);
        if patch.is_some() && asked.delete && !changes.is_empty() {
            return Err(AgentError::Arguments(
                "a team that is deleted has no other changes".into(),
            ));
        }
        let me = self.identify().await?.address.agent;
        let from = || Sender::Agent(me.clone());
        let free = patch.map(|patch| {
            Request::Team(TeamAsk::Change {
                from: from(),
                team: team.clone(),
                patch,
                why: why.clone(),
            })
        });
        let guarded = changes.into_iter().map(|change| {
            Request::Change(ChangeAsk::Ask {
                from: from(),
                change,
                why: why.clone(),
            })
        });
        // After a rename the others would not find the team, so that goes last.
        let is_last = asked.name.is_some() || asked.delete;
        let mut requests: Vec<_> = guarded.collect();
        if let Some(free) = free {
            let place = if is_last { requests.len() } else { 0 };
            requests.insert(place, free);
        }
        if requests.is_empty() {
            return Err(AgentError::Arguments("nothing is to change".into()));
        }
        let mut out = String::new();
        for request in &requests {
            match self.client.request(request).await {
                Ok(Reply::ChangeWaits { change }) => out += &waits(&change),
                Ok(Reply::Done) => out += "Changed. The Human sees that it was you.\n",
                Ok(_) => return Err(AgentError::UnexpectedReply),
                Err(error) if out.is_empty() => return Err(error.into()),
                Err(error) => {
                    let failure = AgentError::from(error).failure();
                    out += &format!("The rest was not asked for:\n{failure}\n");
                    break;
                }
            }
        }
        Ok(out)
    }
}

fn waits(change: &ChangeInfo) -> String {
    let mut out = format!(
        "Asked, id {}. Nothing has changed yet: the Human decides in murmur. Do not ask again, and \
         go on with what does not depend on it.\n",
        ids::short(change.id)
    );
    if let Some(blocked) = &change.blocked {
        let (what, fix) = (&blocked.message, &blocked.fix);
        out += &format!("The Human cannot allow it yet: {what}. {fix}\n");
    }
    out
}

fn approval(policy: Policy) -> &'static str {
    match policy {
        Policy::Ask => "ask",
        Policy::Auto => "auto",
        Policy::Inbox => "inbox",
        Policy::Block => "block",
    }
}

/// Everything about a team that an agent may know.
fn whole(me: &Identity, team: &TeamInfo, max: usize) -> String {
    let mut out = format!("Team @{}\n", team.name);
    for member in &team.members {
        let roles = team_text::roles_in(team, member);
        let roles: Vec<_> = roles.into_iter().map(team_text::role).collect();
        let you = if *member == me.address { " (you)" } else { "" };
        out += &format!(
            "  {member}{you}: {}\n",
            match roles.is_empty() {
                true => "no role, so it gets no tasks".into(),
                false => roles.join(", "),
            }
        );
    }
    let Some(settings) = &team.settings else {
        return out;
    };
    if let Some(policy) = settings.approval {
        out += &format!(
            "Approval of messages between members: {}\n",
            approval(policy)
        );
    }
    if settings.tasks {
        let finisher = match settings.finisher {
            Finisher::Reviewer => "the reviewer",
            Finisher::Human => "the Human",
        };
        let projects = settings.projects.iter().map(|one| {
            let name = text::quoted(&one.name, 60);
            format!("{} {name}", frame::key(&one.key))
        });
        out += &format!(
            "Tasks: on, written in {}, finished by {finisher}. Projects: {}\n",
            settings.language.name(),
            crate::overview::names(projects, 1_000),
        );
    } else {
        out += "Tasks: off\n";
    }
    let texts = team_text::written(&me.status, team, max.saturating_sub(out.len() + 200));
    if texts.is_empty() {
        return out + "It has no purpose, \"done means\" or rules yet.\n";
    }
    format!(
        "{out}<murmur-team name=\"{}\">\n{texts}</murmur-team>\n",
        team.name
    )
}
