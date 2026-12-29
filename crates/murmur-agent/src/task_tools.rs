//! The tools for tasks. An agent asks for a step, and the engine decides by the
//! table in `TaskAct::allowed`. What only the Human or murmur may do is not
//! offered here, so that no text can talk an agent into it.

mod refusals;

use murmur_core::Address;
use murmur_proto::{
    Language, NamedAct, PlaneId, Refused, Reply, Request, Sender, Status, Task, TaskAct, TaskAsk,
    TaskDraft, TaskState, TeamInfo,
};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

pub(crate) use refusals::Refusals;
use refusals::number;

use crate::{
    AgentError,
    form::{check_draft, check_note},
    frame,
    identity::Identity,
    team_tools::find_team,
    tools::Caller,
};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TasksArguments {
    /// Show this one in full, such as SHOP-12
    #[serde(default)]
    task: Option<String>,
    /// Only those of this team
    #[serde(default)]
    team: Option<String>,
    /// Also those that are done or cancelled
    #[serde(default)]
    closed: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskNewArguments {
    /// The team whose task it is
    team: String,
    /// 10 to 80 characters: what somebody can do or gets afterwards. No code, no "how"
    title: String,
    /// What it is good for, in one or two sentences
    why: String,
    /// How anybody can tell that it is done, without knowing the code
    done_when: String,
    /// What is not part of it. Leave it out if that is clear
    #[serde(default)]
    not: String,
    /// The key of the team's project, such as SHOP. Only needed if it has several
    #[serde(default)]
    project: Option<String>,
    /// Only an idea for later, which nobody begins now
    #[serde(default)]
    later: bool,
    /// The key of a task to write again with these texts, instead of a new one. Only by the lead
    #[serde(default)]
    rewrite: Option<String>,
    /// Repeats exactly the same after it was refused, because the refusal is wrong here
    #[serde(default)]
    sure: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskGiveArguments {
    /// Such as SHOP-12
    task: String,
    /// agent@machine, a member of the task's team
    to: String,
    /// What helps this agent, such as the folder, the branch or technical hints. Only it reads this
    #[serde(default)]
    note: String,
    /// It reviews the task instead of doing it
    #[serde(default)]
    review: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Step {
    /// By its worker: it is done, and somebody else should look at it
    Finished,
    /// Something else has to happen first
    Waiting,
    /// You cannot do it, or the lead takes it back. It goes to "To do"
    Cannot,
    /// By its reviewer: something is missing
    GiveBack,
    /// By its reviewer: you tried it, and it does what it should
    Accept,
    /// By the lead: not now
    Later,
    /// By the lead: open it again, or take it out of "Later"
    ToDo,
    /// By the lead: nobody needs it any more
    Cancel,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskMoveArguments {
    /// Such as SHOP-12
    task: String,
    to: Step,
    /// Everybody can read it in Plane. Finished: what somebody can do now, without files or code. Waiting: what for. Give back: everything that is missing. Else the reason. Not needed for accept
    #[serde(default)]
    text: String,
    /// Only for finished: how you checked it yourself, and where the reviewer finds it
    #[serde(default)]
    checked: String,
    /// Repeats exactly the same after it was refused, because the refusal is wrong here
    #[serde(default)]
    sure: bool,
}

fn language_of(status: &Status, team: Option<&TeamInfo>, task: &str) -> Option<Language> {
    let of_task = || {
        let found = status
            .tasks
            .iter()
            .find(|one| one.key.eq_ignore_ascii_case(task))?;
        status.teams.iter().find(|team| team.name == found.team)
    };
    let team = team.or_else(of_task)?;
    team.settings.as_ref().map(|all| all.language)
}

/// The project that is meant, among those of the team.
fn project(team: &TeamInfo, typed: Option<&str>) -> Result<Option<PlaneId>, AgentError> {
    let Some(typed) = typed.map(str::trim).filter(|typed| !typed.is_empty()) else {
        return Ok(None);
    };
    let mut projects = team.settings.iter().flat_map(|all| &all.projects);
    let found = projects.find(|one| one.key.eq_ignore_ascii_case(typed));
    match found {
        Some(one) => Ok(Some(one.id.clone())),
        None => Err(AgentError::Refused(Refused::PlaneProject(
            crate::text::line(typed, 40),
        ))),
    }
}

impl Caller<'_> {
    pub(crate) async fn tasks(&mut self, asked: TasksArguments) -> Result<String, AgentError> {
        let me = self.identify().await?;
        if let Some(task) = asked.task {
            let task = task.trim().to_owned();
            return match self.request(TaskAsk::Show { task }).await? {
                Reply::Task(task) => Ok(whole(&task, &me)),
                _ => Err(AgentError::UnexpectedReply),
            };
        }
        let team = asked.team.map(|team| find_team(&me.status, &team));
        let ask = TaskAsk::List {
            team: team.transpose()?.map(|team| team.name.clone()),
            closed: asked.closed,
        };
        let Reply::Tasks(list) = self.request(ask).await? else {
            return Err(AgentError::UnexpectedReply);
        };
        let mut out = String::new();
        if let Some(problem) = &list.problem {
            let (why, fix) = (&problem.why, &problem.fix);
            out += &format!("Note: {}, because {why}. {fix}\n", problem.message);
        } else if list.tasks.is_empty() {
            out += "There are no such tasks.\n";
        }
        let tasks: Vec<_> = list.tasks.iter().collect();
        out += &frame::task_lines(&tasks, Some(&me.address), frame::TOOL_BUDGET);
        if list.more {
            out += "There are more tasks than fit. Ask for those of one team.\n";
        }
        Ok(out)
    }

    pub(crate) async fn task_new(
        &mut self,
        refusals: &Refusals,
        asked: TaskNewArguments,
    ) -> Result<String, AgentError> {
        let me = self.identify().await?;
        let team = find_team(&me.status, &asked.team)?;
        let language = language_of(&me.status, Some(team), "");
        let draft = TaskDraft {
            title: asked.title.trim().into(),
            why: asked.why.trim().into(),
            done_when: asked.done_when.trim().into(),
            not: asked.not.trim().into(),
        };
        let texts = [&draft.title, &draft.why, &draft.done_when, &draft.not];
        let texts = number(&texts.map(String::as_str));
        let sure = refusals.judge(texts, check_draft(&draft, language), asked.sure, language)?;
        let act = match asked.rewrite {
            Some(task) => TaskAct::Edit {
                task: task.trim().into(),
                draft,
            },
            None => TaskAct::New {
                team: team.name.clone(),
                project: project(team, asked.project.as_deref())?,
                draft,
                module: None,
                later: asked.later,
            },
        };
        let is_lead = me.status.lead.as_ref() == Some(&me.address);
        let next = match (&act, is_lead) {
            (TaskAct::New { later: true, .. }, true) => "Nobody begins it now.",
            (TaskAct::New { .. }, true) => "Give it to a worker with task_give.",
            (TaskAct::New { .. }, false) => {
                "This is a wish. The lead gets it and decides, so do not begin it by yourself."
            }
            _ => "Its worker is told what changed.",
        };
        let answer = self.act(&me, act, sure, next).await;
        refusals.note(texts, &answer);
        answer
    }

    pub(crate) async fn task_give(
        &mut self,
        asked: TaskGiveArguments,
    ) -> Result<String, AgentError> {
        let me = self.identify().await?;
        let to: Address = asked.to.trim().parse()?;
        let task = asked.task.trim().to_owned();
        if asked.review {
            if !asked.note.trim().is_empty() {
                return Err(AgentError::Arguments(
                    "a reviewer gets no note: it reads the task and its result".into(),
                ));
            }
            let act = TaskAct::Review { task, by: to };
            let next = "It is told when there is something to review.";
            return self.act(&me, act, false, next).await;
        }
        let note = asked.note;
        let act = TaskAct::Give { task, to, note };
        let next = "It gets the task as a message, which the Human may have to allow first. murmur \
                    tells you when something happens, so do not ask how it goes.";
        self.act(&me, act, false, next).await
    }

    pub(crate) async fn task_move(
        &mut self,
        refusals: &Refusals,
        asked: TaskMoveArguments,
    ) -> Result<String, AgentError> {
        let me = self.identify().await?;
        let task = asked.task.trim().to_owned();
        let language = language_of(&me.status, None, &task);
        let (text, checked) = (asked.text.trim(), asked.checked.trim());
        let is_finished = asked.to == Step::Finished;
        if !checked.is_empty() && !is_finished {
            return Err(AgentError::Arguments(
                "checked is only for finished: put everything else into text".into(),
            ));
        }
        if asked.to == Step::Accept && !text.is_empty() {
            return Err(AgentError::Arguments(
                "accept takes no text: if something is missing, give the task back".into(),
            ));
        }
        let texts = number(&[&task, text, checked]);
        let mut sure = false;
        if asked.to != Step::Accept {
            let mut result = check_note("text", text, language, is_finished);
            if is_finished {
                result = result.and_then(|()| check_note("checked", checked, language, false));
            }
            sure = refusals.judge(texts, result, asked.sure, language)?;
        }
        let said = text.to_owned();
        let (act, next) = match asked.to {
            Step::Finished => {
                let checked = checked.to_owned();
                let act = TaskAct::Finish {
                    task,
                    result: said,
                    checked,
                };
                (
                    act,
                    "Somebody else looks at it now. murmur tells them and the lead, so send \
                     nobody a message about it. You are free for the next one.",
                )
            }
            Step::Waiting => {
                let act = TaskAct::Wait { task, what: said };
                (act, "The lead sees that. Go on once it is there.")
            }
            Step::Cannot => {
                let act = TaskAct::Stop { task, why: said };
                (
                    act,
                    "The lead sees that. Leave what you have in a state others can use.",
                )
            }
            Step::GiveBack => {
                let act = TaskAct::GiveBack {
                    task,
                    missing: said,
                };
                (
                    act,
                    "murmur tells its worker what is missing, so send nobody a message about it.",
                )
            }
            Step::Accept => (
                TaskAct::Accept { task },
                "murmur tells the lead, so send nobody a message about it. There is nothing more \
                 to do.",
            ),
            Step::Later | Step::ToDo => {
                let to = match asked.to {
                    Step::Later => TaskState::Later,
                    _ => TaskState::ToDo,
                };
                let act = TaskAct::Move {
                    task,
                    to,
                    why: said,
                };
                (act, "")
            }
            Step::Cancel => {
                let act = TaskAct::Cancel { task, why: said };
                (act, "Its worker is told to stop.")
            }
        };
        let answer = self.act(&me, act, sure, next).await;
        refusals.note(texts, &answer);
        answer
    }

    async fn act(
        &mut self,
        me: &Identity,
        act: NamedAct,
        sure: bool,
        next: &str,
    ) -> Result<String, AgentError> {
        let from = Sender::Agent(me.address.agent.clone());
        match self.request(TaskAsk::Act { from, act, sure }).await? {
            Reply::Task(task) => {
                let info = &task.info;
                let (key, state) = (frame::key(&info.key), info.state.word());
                let plane = match info.sent {
                    true => "",
                    false => " It is not in Plane yet; murmur takes care of that.",
                };
                Ok(format!("{key} is now in \"{state}\".{plane} {next}\n"))
            }
            Reply::Done => Ok(format!("Done. {next}\n")),
            _ => Err(AgentError::UnexpectedReply),
        }
    }

    async fn request(&mut self, ask: TaskAsk) -> Result<Reply, AgentError> {
        Ok(self.client.request(&Request::Task(ask)).await?)
    }
}

fn whole(task: &Task, me: &Identity) -> String {
    frame::task(task, Some(&me.address), frame::TOOL_BUDGET / 2)
}
