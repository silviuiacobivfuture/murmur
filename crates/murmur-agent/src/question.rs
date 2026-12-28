//! Questions that Claude Code asks with choices. They show in the terminal as
//! always. Meanwhile a hook waits for an answer from murmur, and whichever comes
//! first counts.

use std::{collections::BTreeMap, time::Duration};

use murmur_client::Client;
use murmur_core::answer_text;
use murmur_proto::{Ask, Choice, DialogReply, Offer, Pick, Reply, Request};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::time::sleep;

use crate::{
    AgentError, Context, Output,
    context::within,
    hook::Input,
    instances,
    wait::{WAIT_LIMIT, through_restarts},
};

/// The only tool that this is about, also if a hook is called for others.
pub(crate) const TOOL: &str = "AskUserQuestion";
const LIMIT: Duration = Duration::from_secs(2);

/// What the tool is given. Whatever else is in it goes back to Claude Code as it
/// was.
#[derive(Deserialize)]
struct Asked {
    questions: Vec<Question>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Question {
    question: String,
    #[serde(default)]
    header: String,
    #[serde(default)]
    options: Vec<Choosable>,
    #[serde(default)]
    multi_select: bool,
}

#[derive(Deserialize)]
struct Choosable {
    label: String,
    #[serde(default)]
    description: String,
    /// Some versions show an example next to a choice.
    #[serde(default)]
    preview: Option<String>,
}

impl From<Question> for Choice {
    fn from(question: Question) -> Self {
        let options = question.options.into_iter().map(|option| Offer {
            label: option.label,
            description: match option.preview.filter(|preview| !preview.is_empty()) {
                Some(preview) => format!("{}\n\n{preview}", option.description),
                None => option.description,
            },
        });
        Self {
            text: question.question,
            header: question.header,
            options: options.collect(),
            several: question.multi_select,
        }
    }
}

/// `None` for another tool, and for questions in a form that is not known here.
fn choices(input: &Input) -> Option<Vec<Choice>> {
    if input.tool_name != TOOL {
        return None;
    }
    let asked = Asked::deserialize(&input.tool_input).ok()?;
    Some(asked.questions.into_iter().map(Choice::from).collect())
}

/// The `PermissionRequest` hook for `AskUserQuestion`: opens a dialog and waits
/// until it is over. Prints the answer if it came from murmur, and nothing
/// otherwise. Silent at once if this instance is not enabled.
pub(crate) async fn ask(input: &Input, context: &Context) -> Result<Output, AgentError> {
    let Some(choices) = choices(input) else {
        return Ok(Output::default());
    };
    // A daemon that hangs looks like one that waits, so it has to say first that
    // it knows this instance.
    within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        let claude_session = input.session_id.clone();
        let request = Request::FindAgent { claude_session };
        Ok(client.request(&request).await?)
    })
    .await?;
    let request = Request::OpenDialog {
        claude_session: input.session_id.clone(),
        key: key(),
        ask: Ask::Questions(choices.clone()),
    };
    let again = input.turn(true, false, None);
    let reply = tokio::select! {
        reply = through_restarts(context, &request, &again) => reply,
        // Claude Code would stop it soon.
        () = sleep(WAIT_LIMIT) => None,
        // Nobody could read the answer.
        () = instances::claude_ended(context) => None,
    };
    let Some(Reply::DialogAnswered {
        answer: Some(DialogReply::Picks(picks)),
    }) = reply
    else {
        return Ok(Output::default());
    };
    Ok(answer(&input.tool_input, &choices, &picks).unwrap_or_default())
}

/// Only has to differ from those of other hooks on this machine.
pub(crate) fn key() -> String {
    use std::hash::{BuildHasher, RandomState};
    // Each state has random keys of its own.
    let random = || RandomState::new().hash_one(std::process::id());
    format!("{:016x}{:016x}", random(), random())
}

/// Tells Claude Code what was picked, as if it had been picked in the terminal.
/// `None` if the answer does not fit, and then the terminal goes on asking.
fn answer(input: &Value, choices: &[Choice], picks: &[Pick]) -> Option<Output> {
    if choices.len() != picks.len() {
        return None;
    }
    let (mut answers, mut annotations) = (Map::new(), Map::new());
    for (choice, pick) in choices.iter().zip(picks) {
        let options = pick.options.iter();
        let labels = options.map(|option| choice.options.get(usize::from(*option)));
        let labels: Option<Vec<_>> = labels.map(|o| o.map(|o| o.label.as_str())).collect();
        let text = answer_text(&labels?, &pick.other, choice.several);
        if text.is_empty() {
            return None;
        }
        answers.insert(choice.text.clone(), text.into());
        let notes = pick.notes.trim();
        if !notes.is_empty() {
            annotations.insert(choice.text.clone(), json!({ "notes": notes }));
        }
    }
    let mut input = input.as_object()?.clone();
    input.insert("answers".into(), answers.into());
    if !annotations.is_empty() {
        input.insert("annotations".into(), annotations.into());
    }
    let output = json!({
        "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": { "behavior": "allow", "updatedInput": input }
        }
    });
    Some(Output {
        stdout: format!("{output}\n"),
        ..Output::default()
    })
}

/// The `PostToolUse` hook for the same tool: tells the daemon that the question
/// was answered. It alone shows that the terminal was first.
pub(crate) async fn answered(input: &Input, context: &Context) -> Result<Output, AgentError> {
    let Some(choices) = choices(input) else {
        return Ok(Output::default());
    };
    let answers = input.tool_response.get("answers");
    let answers = answers.and_then(|answers| BTreeMap::deserialize(answers).ok());
    let request = Request::DialogDone {
        claude_session: input.session_id.clone(),
        ask: Ask::Questions(choices),
        answers: answers.unwrap_or_default(),
    };
    within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        Ok(client.request(&request).await?)
    })
    .await?;
    Ok(Output::default())
}
