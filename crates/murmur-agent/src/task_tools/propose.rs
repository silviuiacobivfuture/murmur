//! Proposals: what an agent that does not lead wants to have done, and how the lead answers.

use murmur_core::Address;
use murmur_proto::{Judged, Proposal, RoomSettings, TaskAct};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

use crate::{
    AgentError,
    form::{Fault, check_note},
    frame, text,
    tools::Caller,
};

pub(super) const WAITS: &str = "It waits for the lead, also for the next one if there is none \
    now. murmur tells you the answer. Do not begin it by yourself.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Answer {
    /// It is a task now. Without `task`, murmur creates it just as it was proposed
    Added,
    /// The task has the text now that was proposed for it. Without `task`, murmur changes it just as it was proposed
    Changed,
    /// Another task has it already, or has it now. Name that one in `task`
    Joined,
    /// Not wanted. Say why in `text`
    Refused,
}

impl Answer {
    fn judged(self) -> Judged {
        match self {
            Self::Added => Judged::Added,
            Self::Changed => Judged::Changed,
            Self::Joined => Judged::Joined,
            Self::Refused => Judged::Refused,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskAnswerArguments {
    /// The key of the proposal, as `tasks` shows it
    proposal: String,
    answer: Answer,
    /// The key of the task that it became or that it was joined with, such as SHOP-12
    #[serde(default)]
    task: Option<String>,
    /// For whoever proposed it. Needed if you refuse it
    #[serde(default)]
    text: String,
}

/// A lone agent both leads and works.
pub(crate) fn is_alone(status: &murmur_proto::Status) -> bool {
    let own = status.machines.iter().filter(|machine| !machine.is_foreign);
    own.map(|machine| machine.agents.len()).sum::<usize>() <= 1
}

/// Those that wait, with all of their text. An agent wrote them, so they are marked.
pub(super) fn listed(all: &[Proposal], me: &Address, is_lead: bool) -> String {
    let mut out = String::new();
    for one in all {
        let by = match &one.by {
            Some(by) if by == me => "you".into(),
            Some(by) => by.to_string(),
            None => "an agent that left".into(),
        };
        let what = match &one.about {
            Some(task) => format!("another text for {}", frame::key(task)),
            None => "a task".into(),
        };
        let state = match &one.answer {
            Some(answer) => answer.words(),
            None => "waits for the lead".into(),
        };
        let said = text::block(&format!("{}\n{}", one.title, one.text), 2_000);
        out += &format!(
            "<murmur-proposal id=\"{}\">\nProposed by {by}: {what}. It {state}.\n{}\n\
             </murmur-proposal>\n",
            frame::key(&one.key),
            said.text
        );
    }
    if is_lead && all.iter().any(|one| one.answer.is_none()) {
        out += "Answer each one that waits with `task_answer`.\n";
    }
    out
}

/// For the text at the start of the lead.
pub(crate) fn waiting(all: &[Proposal], settings: &RoomSettings) -> Option<String> {
    let count = all.len();
    (count > 0 && settings.tasks).then(|| {
        format!(
            "Proposals of agents that wait for your answer: {count}. Read them with `tasks`, \
             and answer with `task_answer`.\n"
        )
    })
}

impl Caller<'_> {
    pub(crate) async fn task_answer(
        &mut self,
        asked: TaskAnswerArguments,
    ) -> Result<String, AgentError> {
        let me = self.identify().await?;
        let note = asked.text.trim().to_owned();
        let task = asked.task.map(|task| task.trim().to_owned());
        let task = task.filter(|task| !task.is_empty());
        if asked.answer == Answer::Refused && note.is_empty() {
            return Err(AgentError::Arguments(
                "a refusal needs `text`: say why, so that it is not proposed again".into(),
            ));
        }
        if asked.answer == Answer::Joined && task.is_none() {
            return Err(AgentError::Arguments(
                "name in `task` with which one it is joined".into(),
            ));
        }
        // Only a refusal needs a text.
        let checked = match note.is_empty() {
            true => Ok(()),
            false => check_note("text", &note, None, false),
        };
        if let Err(Fault::Never(refused)) = checked {
            let language = Some(me.status.settings.language);
            return Err(AgentError::Form { refused, language });
        }
        let next = match (asked.answer, &task) {
            (Answer::Added, None) => {
                "murmur tells whoever proposed it. Say with `task_plan` what can go wrong with \
                 it, and then give it with `task_give`."
            }
            _ => "murmur tells whoever proposed it, so send no message about it.",
        };
        let act = TaskAct::Judge {
            proposal: asked.proposal.trim().to_owned(),
            verdict: asked.answer.judged(),
            task,
            note,
        };
        self.act(&me, act, false, next).await
    }
}
