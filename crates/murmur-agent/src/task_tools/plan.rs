//! `task_plan`, and what `task_new` says besides the text of a task: the goal that it is
//! a part of, what comes before it, what can go wrong, and what the Human has to answer.

use murmur_proto::{
    Check, NamedAct, PlaneId, Planned, Priority, Refused, Risk, RoomSettings, Sender, TaskAsk,
    TaskPlan, TaskQuestion, day_end,
};

use super::{
    Refusals,
    arguments::{Danger, PriorityWord, QuestionArguments, TaskPlanArguments},
    free::is_free,
    refusals::number,
};
use crate::{
    AgentError,
    form::{Fault, check_note, risky_word},
    identity::Identity,
    text,
    tools::Caller,
};

impl Danger {
    pub(super) fn risk(self) -> Risk {
        match self {
            Self::Nothing => Risk::Nothing,
            Self::Money => Risk::Money,
            Self::PrivateData => Risk::PrivateData,
            Self::Access => Risk::Access,
            Self::NoWayBack => Risk::NoWayBack,
        }
    }
}

impl PriorityWord {
    fn priority(self) -> Priority {
        match self {
            Self::Urgent => Priority::Urgent,
            Self::High => Priority::High,
            Self::Medium => Priority::Medium,
            Self::Low => Priority::Low,
            Self::None => Priority::None,
        }
    }
}

fn key(typed: String) -> Option<String> {
    let typed = typed.trim().to_owned();
    (!typed.is_empty()).then_some(typed)
}

/// Without `after` the order stays as it is.
pub(super) fn plan_of(
    goal: bool,
    (part_of, after): (Option<String>, Option<Vec<String>>),
    danger: Option<Danger>,
    questions: Vec<QuestionArguments>,
    (due, minutes, priority): (Option<String>, Option<u64>, Option<PriorityWord>),
) -> Result<TaskPlan, AgentError> {
    let question = |one: QuestionArguments| TaskQuestion {
        ask: one.ask.trim().into(),
        proposed: one.proposed.trim().into(),
    };
    let due = match due.as_deref().map(str::trim) {
        None | Some("") => None,
        Some("none") => Some(0),
        Some(day) => Some(day_end(day).ok_or_else(|| {
            AgentError::Arguments("`due` has to be a day such as 2027-01-05, or none".into())
        })?),
    };
    Ok(TaskPlan {
        goal,
        part_of: part_of.and_then(key),
        after: after.map(|all| all.into_iter().filter_map(key).collect()),
        risk: danger.map(Danger::risk),
        questions: questions.into_iter().map(question).collect(),
        due,
        expect: minutes.map(|minutes| minutes.saturating_mul(60_000)),
        priority: priority.map(PriorityWord::priority),
    })
}

/// Whether risky work is asked about in a project. `None`: the only one there is.
pub(super) fn is_careful(settings: &RoomSettings, project: Option<&PlaneId>) -> bool {
    let mut projects = settings.projects.iter();
    let found = match project {
        Some(id) => projects.find(|one| one.id == *id),
        None => projects.next().filter(|_| settings.projects.len() == 1),
    };
    found.is_some_and(|one| settings.rules_of(&one.key).has(Check::Careful))
}

/// Doubts it once if nothing can go wrong with something that sounds as if it could.
pub(super) fn doubt(risk: Option<Risk>, texts: &[&str]) -> Result<(), Fault> {
    let word = texts.iter().find_map(|text| risky_word(text));
    match (risk, word) {
        (Some(Risk::Nothing), Some(word)) => Err(Fault::Unsure(Refused::TaskForm(format!(
            "`can_go_wrong` is \"nothing\", but it has {} in it",
            text::quoted(&word, 40)
        )))),
        _ => Ok(()),
    }
}

impl Caller<'_> {
    pub(crate) async fn task_plan(
        &mut self,
        refusals: &Refusals,
        asked: TaskPlanArguments,
    ) -> Result<String, AgentError> {
        let me = self.identify().await?;
        let task = asked.task.trim().to_owned();
        let place = (asked.part_of, asked.after);
        let time = (asked.due, asked.expected_minutes, asked.priority);
        let plan = plan_of(false, place, asked.can_go_wrong, asked.questions, time)?;
        if plan == TaskPlan::default() {
            return Err(AgentError::Arguments(
                "it says nothing: use part_of, after, can_go_wrong, questions, priority, due \
                 or expected_minutes"
                    .into(),
            ));
        }
        let mut open = me.status.tasks.iter();
        let title = open.find(|one| one.key.eq_ignore_ascii_case(&task));
        let title = title.map(|one| one.title.clone()).unwrap_or_default();
        let texts = number(&["plan", &task, &title]);
        let checked = match is_free(&me, &task) {
            true => Ok(()),
            false => doubt(plan.risk, &[&title]),
        };
        let sure = refusals.judge(texts, checked, asked.sure, None)?;
        let next = "murmur hands it out by itself once nothing holds it back.";
        self.plan(&me, Planned::Known(task), plan, sure, next).await
    }

    /// Asks for all of it at once, so that no task is there without its place.
    pub(super) async fn plan(
        &mut self,
        me: &Identity,
        task: Planned<murmur_core::Address, String>,
        plan: TaskPlan,
        sure: bool,
        next: &str,
    ) -> Result<String, AgentError> {
        for one in &plan.questions {
            for (name, text) in [("ask", &one.ask), ("proposed", &one.proposed)] {
                let language = Some(me.status.settings.language);
                if let Err(Fault::Never(refused)) = check_note(name, text, None, false) {
                    return Err(AgentError::Form { refused, language });
                }
            }
        }
        let from = Sender::Agent(me.address.agent.clone());
        let ask = TaskAsk::Plan {
            from,
            task,
            plan,
            sure,
        };
        self.done(ask, next).await
    }

    /// Writes a new task with its place.
    pub(super) async fn plan_new(
        &mut self,
        me: &Identity,
        act: NamedAct,
        plan: TaskPlan,
        sure: bool,
        next: &str,
    ) -> Result<String, AgentError> {
        self.plan(me, Planned::New(act), plan, sure, next).await
    }
}
