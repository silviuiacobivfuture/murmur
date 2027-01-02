//! The tools for tasks. An agent asks for a step, and the engine decides by the
//! table in `TaskAct::allowed`. What only the Human or murmur may do is not
//! offered here, so that no text can talk an agent into it.

mod arguments;
mod check;
mod free;
mod plan;
mod propose;
mod refusals;
mod way;
mod whole;

use murmur_core::Address;
use murmur_proto::{
    NamedAct, PlaneId, Planned, Reply, Request, Risk, RoomSettings, Sender, TaskAct, TaskAsk,
    TaskDraft, TaskPlan, TaskState, as_done_when,
};

use arguments::Step;
pub(crate) use arguments::{
    TaskCheckArguments, TaskGiveArguments, TaskMoveArguments, TaskNewArguments, TaskPlanArguments,
    TasksArguments,
};
use free::{is_free, is_free_project, let_pass};
use plan::{doubt, is_careful, plan_of};
pub(crate) use propose::{TaskAnswerArguments, is_alone, waiting};
pub(crate) use refusals::Refusals;
use refusals::number;
use whole::whole;

use crate::{
    AgentError, clock,
    form::{check_draft, check_note},
    frame,
    identity::Identity,
    room_tools::find_project,
    text,
    tools::Caller,
};

/// The project that is meant, among those of the room.
fn project(settings: &RoomSettings, typed: Option<&str>) -> Result<Option<PlaneId>, AgentError> {
    let typed = typed.filter(|typed| !typed.trim().is_empty());
    let found = typed.map(|typed| find_project(settings, typed));
    Ok(found.transpose()?.map(|one| one.id.clone()))
}

impl Caller<'_> {
    pub(crate) async fn tasks(&mut self, asked: TasksArguments) -> Result<String, AgentError> {
        if asked.how {
            return Ok(way::text().to_owned());
        }
        let me = self.identify().await?;
        if let Some(task) = asked.task {
            let task = task.trim().to_owned();
            return match self.request(TaskAsk::Show { task }).await? {
                Reply::Task(task) => Ok(whole(&task, &me)),
                _ => Err(AgentError::UnexpectedReply),
            };
        }
        let project = asked.project.as_deref();
        let project = project.map(|typed| find_project(&me.status.settings, typed));
        let ask = TaskAsk::List {
            project: project.transpose()?.map(|one| one.key.clone()),
            closed: asked.closed,
        };
        let Reply::Tasks(list) = self.request(ask).await? else {
            return Err(AgentError::UnexpectedReply);
        };
        let now = text::now();
        let mut out = format!("It is {}.\n", text::utc(now));
        if let Some(at) = me.status.plane.as_ref().and_then(|plane| plane.at) {
            out += &format!("Plane was read {} ago.\n", text::elapsed(at, now));
        }
        if let Some(pace) = clock::pace_of(&me.status, &me.address) {
            out += &format!("{}\n", clock::may_test(pace, &me.address));
        }
        if let Some(problem) = &list.problem {
            let (why, fix) = (&problem.why, &problem.fix);
            out += &format!("Note: {}, because {why}. {fix}\n", problem.message);
        } else if list.tasks.is_empty() && list.proposals.is_empty() {
            out += "There are no such tasks.\n";
        }
        let tasks: Vec<_> = list.tasks.iter().collect();
        out += &frame::task_lines(&tasks, Some(&me.address), frame::TOOL_BUDGET, Some(now));
        if list.more {
            out += "There are more tasks than fit. Ask for those of one project.\n";
        }
        let is_lead = me.status.lead.as_ref() == Some(&me.address);
        out += &propose::listed(&list.proposals, &me.address, is_lead);
        Ok(out)
    }

    pub(crate) async fn task_new(
        &mut self,
        refusals: &Refusals,
        asked: TaskNewArguments,
    ) -> Result<String, AgentError> {
        let me = self.identify().await?;
        let language = Some(me.status.settings.language);
        let draft = TaskDraft {
            title: asked.title.trim().into(),
            why: asked.why.trim().into(),
            done_when: as_done_when(&asked.done_when),
            not: asked.not.trim().into(),
        };
        let texts = [&draft.title, &draft.why, &draft.done_when, &draft.not];
        let texts = number(&texts.map(String::as_str));
        let project = project(&me.status.settings, asked.project.as_deref())?;
        let is_free = match &asked.rewrite {
            Some(task) => is_free(&me, task),
            None => is_free_project(&me.status.settings, project.as_ref()),
        };
        let checked = let_pass(check_draft(&draft, language), is_free);
        let sure = refusals.judge(texts, checked, asked.sure, language)?;
        let is_lead = me.status.lead.as_ref() == Some(&me.address);
        let is_goal = asked.goal;
        let place = (asked.part_of, asked.after);
        let time = (asked.due, asked.expected_minutes, asked.priority);
        let plan = plan_of(is_goal, place, asked.can_go_wrong, asked.questions, time)?;
        let is_new = asked.rewrite.is_none();
        let needs_risk = is_new && is_lead && !is_free && !is_goal;
        if needs_risk && is_careful(&me.status.settings, project.as_ref()) {
            if plan.risk.is_none() {
                return Err(AgentError::Arguments(
                    "`can_go_wrong` is missing: say the worst that can happen if this is done \
                     wrong, or \"nothing\""
                        .into(),
                ));
            }
            let doubted = number(&["risk", &draft.title]);
            let result = doubt(plan.risk, &[&draft.title, &draft.why, &draft.done_when]);
            refusals.judge(doubted, result, asked.sure, language)?;
        }
        let act = match asked.rewrite {
            Some(task) => TaskAct::Edit {
                task: task.trim().into(),
                draft,
            },
            None => TaskAct::New {
                team: None,
                project,
                draft,
                module: None,
                later: asked.later,
            },
        };
        let is_risky = plan.risk.is_some_and(Risk::is_risky);
        let next = match (&act, is_lead) {
            _ if is_free => "",
            (TaskAct::New { .. }, true) if is_goal => {
                "Create its tasks now, each with this key in `part_of`. Then tell the Human in \
                 simple words what the plan is. Do not wait for a yes."
            }
            (TaskAct::New { later: false, .. }, true) if is_risky => {
                "murmur asks the Human first. Give it with task_give all the same: its worker gets \
                 it after the yes."
            }
            (TaskAct::New { later: true, .. }, true) => "Nobody begins it now.",
            (TaskAct::New { .. }, true) => "Give it with task_give to a worker of its project.",
            (_, false) => propose::WAITS,
            _ => "Its worker is told what changed.",
        };
        let answer = match (is_new, &act) {
            (true, _) => self.plan_new(&me, act, plan, sure, next).await,
            // What changes the plan is for the lead too, so a proposal is only the text.
            (false, TaskAct::Edit { task, .. })
                if plan != TaskPlan::default() && (is_lead || is_free) =>
            {
                let task = Planned::Known(task.clone());
                self.act(&me, act, sure, "").await?;
                self.plan(&me, task, plan, sure, next).await
            }
            _ => self.act(&me, act, sure, next).await,
        };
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
        if to == me.address && !note.trim().is_empty() {
            return Err(AgentError::Arguments(
                "a note to yourself reaches nobody: leave it out".into(),
            ));
        }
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
        let language = Some(me.status.settings.language);
        let (text, checked) = (asked.text.trim(), asked.checked.trim());
        let is_finished = asked.to == Step::Finished;
        if !checked.is_empty() && !is_finished {
            return Err(AgentError::Arguments(
                "checked is only for finished: put everything else into text".into(),
            ));
        }
        let is_accept = asked.to == Step::Accept;
        if !asked.tried.is_empty() && !is_accept {
            return Err(AgentError::Arguments("tried is only for accept".into()));
        }
        if !asked.commit.is_empty() && asked.to != Step::Written {
            return Err(AgentError::Arguments("commit is only for written".into()));
        }
        let has_text = !matches!(asked.to, Step::Accept | Step::GoesOn | Step::Claim);
        if !has_text && !text.is_empty() {
            return Err(AgentError::Arguments(
                "accept, goes_on and claim take no text: say in `tried` what you tried. If something is \
                 missing, give the task back, or say what it waits for"
                    .into(),
            ));
        }
        let is_free = is_free(&me, &task);
        let all_tried = asked.tried.join("\n");
        let texts = number(&[&task, text, checked, &all_tried]);
        let mut sure = false;
        if has_text {
            let result = check_note("text", text, language, is_finished);
            let mut result = let_pass(result, is_free);
            if is_finished && !(is_free && checked.is_empty()) {
                result = result.and_then(|()| check_note("checked", checked, language, false));
            }
            sure = refusals.judge(texts, result, asked.sure, language)?;
        }
        if is_accept {
            let mut checked = asked.tried.iter();
            let result = checked.try_for_each(|one| check_note("tried", one, language, true));
            sure = refusals.judge(texts, let_pass(result, is_free), asked.sure, language)?;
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
            Step::Claim => {
                let (to, note) = (me.address.clone(), String::new());
                (
                    TaskAct::Give { task, to, note },
                    "It is yours. Read it in full with `tasks` before you begin.",
                )
            }
            Step::Comment => (
                TaskAct::Comment { task, text: said },
                "Everybody can read it in Plane. It changes nothing about the task.",
            ),
            Step::Written => {
                let commit = Some(asked.commit.trim().to_owned());
                let act = TaskAct::Written {
                    task,
                    what: said,
                    commit: commit.filter(|commit| !commit.is_empty()),
                };
                let next = "It is written, and not tested. You can begin the next task. murmur \
                            tells you when you can test this one. Then say finished.";
                (act, next)
            }
            Step::Waiting => {
                let act = TaskAct::Wait { task, what: said };
                let next = "The lead sees that. Once it is there, say goes_on and go on.";
                (act, next)
            }
            // Without a text it waits no longer.
            Step::GoesOn => {
                let what = String::new();
                (TaskAct::Wait { task, what }, "It waits for nothing now.")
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
                // The machine accepts it with that, or leaves it for the Human to finish.
                match is_free || asked.tried.is_empty() {
                    true => TaskAct::Accept { task },
                    false => TaskAct::Proof {
                        task,
                        tried: asked.tried,
                        points: Vec::new(),
                        text: None,
                    },
                },
                "If it is still in \"Review\", the Human finishes it. murmur tells whoever has to \
                 know, so send nobody a message about it. There is nothing more to do.",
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
        let next = if is_free { "" } else { next };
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
        self.done(TaskAsk::Act { from, act, sure }, next).await
    }

    async fn done(&mut self, ask: TaskAsk, next: &str) -> Result<String, AgentError> {
        match self.request(ask).await? {
            Reply::Task(task) => {
                let info = &task.info;
                let (key, state) = (frame::key(&info.key), info.state.word());
                let plane = match info.sent {
                    true => "",
                    false => " It is not in Plane yet; murmur takes care of that.",
                };
                let held = match &info.place.not_ready {
                    Some(why) => format!(" Nobody can begin it yet: {why}."),
                    None => String::new(),
                };
                Ok(format!("{key} is now in \"{state}\".{plane}{held} {next}")
                    .trim_end()
                    .to_owned()
                    + "\n")
            }
            Reply::Done => Ok(format!("Done. {next}\n")),
            _ => Err(AgentError::UnexpectedReply),
        }
    }

    async fn request(&mut self, ask: TaskAsk) -> Result<Reply, AgentError> {
        Ok(self.client.request(&Request::Task(ask)).await?)
    }
}
