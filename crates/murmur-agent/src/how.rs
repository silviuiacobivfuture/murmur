//! The texts that tell an agent how to work: of its Human for all agents, of the room,
//! and for it alone. The daemon makes them, see `murmur_proto::ContextRead`.
//!
//! They have a hook of their own, since Claude Code takes only so much from each. An
//! agent gets all of them at its start, and what changed on its next turn. What it was
//! told last is kept beside the note of its Claude process, as `told` does it.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use murmur_client::{Client, instances::folder};
use murmur_core::{Address, quote};
use murmur_proto::{
    CONTEXT_MARKS, ContextAsk, ContextOf, ContextPart, ContextRead, ContextReply, ContextWay,
    MAX_CONTEXT_NOTE, Reply, Request, Sender, context_gone,
};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use crate::{
    AgentError, Context, Output,
    context::within,
    hook::{Input, add_context},
    identity::identify,
    ids,
    tools::Caller,
};

const LIMIT: Duration = Duration::from_secs(2);
/// Beside a message that wakes an agent, in units.
pub(crate) const BESIDE: usize = 4_500;
const LATER: &str = "The texts about how you work changed. Read them with the tool `context`.\n";
const CHANGED: &str = "This changed in how you work:\n";

/// What the start of this Claude says about the texts.
#[derive(Debug, Clone, Default)]
pub struct Texts {
    /// Those in its system prompt, see `CONTEXT_MARKS`.
    pub known: Option<String>,
    /// Its plugin is from before the texts had a hook, so the other hooks tell them.
    /// Claude Code keeps the plugin with which a session began.
    pub is_old_plugin: bool,
}

impl Texts {
    pub(crate) fn from_env() -> Self {
        let root = std::env::var_os("CLAUDE_PLUGIN_ROOT").map(PathBuf::from);
        Self {
            known: std::env::var(CONTEXT_MARKS).ok(),
            is_old_plugin: root.is_some_and(|root| lacks_hook(&root)),
        }
    }

    fn knows(&self, part: &ContextPart) -> bool {
        let known = self.known.as_deref().unwrap_or_default();
        known.split(';').any(|one| one == part.named_mark())
    }

    /// What to say of those in its system prompt that are gone.
    fn gone(&self, read: &ContextRead) -> String {
        let known = self.known.as_deref().unwrap_or_default().split(';');
        let keys = known.filter_map(|one| Some(one.split_once('=')?.0));
        let gone = keys.filter(|key| read.parts.iter().all(|part| part.key != *key));
        gone.filter_map(context_gone)
            .map(|line| format!("{line}\n"))
            .collect()
    }
}

fn lacks_hook(plugin: &Path) -> bool {
    let hooks = fs::read_to_string(plugin.join("hooks").join("hooks.json"));
    hooks.is_ok_and(|hooks| !hooks.contains("\"context\""))
}

#[derive(Default, Serialize, Deserialize)]
struct Told {
    claude_session: String,
    marks: BTreeMap<String, String>,
}

fn path(context: &Context) -> Option<PathBuf> {
    let folder = folder(&context.socket)?;
    Some(folder.join(format!("{}.how", context.claude_pid?)))
}

async fn read(client: &mut Client, me: &Address, whole: bool) -> Result<ContextRead, AgentError> {
    let agent = me.clone();
    let ask = Request::Context(ContextAsk::AsRead { agent, whole });
    match client.request(&ask).await? {
        Reply::Context(ContextReply::Read(read)) => Ok(read),
        _ => Err(AgentError::UnexpectedReply),
    }
}

/// The hook `context`: at the start and before each prompt.
pub(crate) async fn hook(input: &Input, context: &Context) -> Result<Output, AgentError> {
    let is_start = input.hook_event_name == "SessionStart";
    let text = within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        let me = identify(&mut client, &input.session_id).await?.address;
        Ok(match is_start {
            true => all(&mut client, input, context, &me).await,
            false => news(&mut client, input, context, &me, usize::MAX).await,
        })
    })
    .await?;
    Ok(match text.is_empty() {
        true => Output::default(),
        false => add_context(&input.hook_event_name, &text),
    })
}

/// Everything but what is in the system prompt, for a Claude that starts or whose
/// conversation was made shorter. Empty if there is nothing, or it cannot be read now.
pub(crate) async fn all(
    client: &mut Client,
    input: &Input,
    context: &Context,
    me: &Address,
) -> String {
    let Ok(read) = read(client, me, false).await else {
        return String::new();
    };
    remember(context, &input.session_id, &read, |_| true);
    let new = |part: &&ContextPart| !context.texts.knows(part);
    join(&read.intro, read.parts.iter().filter(new)) + &context.texts.gone(&read)
}

/// What is different since this agent was told last, in at most `max` units.
pub(crate) async fn news(
    client: &mut Client,
    input: &Input,
    context: &Context,
    me: &Address,
    max: usize,
) -> String {
    let Some(path) = path(context) else {
        return String::new();
    };
    let told = fs::read(path).ok();
    let told = told.and_then(|bytes| serde_json::from_slice::<Told>(&bytes).ok());
    let told = told.filter(|told| told.claude_session == input.session_id);
    let is_first = told.is_none();
    let told = told.unwrap_or_default().marks;
    let Ok(read) = read(client, me, false).await else {
        return String::new();
    };
    let is_told = |part: &ContextPart| match is_first {
        // Just enabled, or started by murmur to lead.
        true => context.texts.knows(part),
        false => told.get(&part.key) == Some(&part.mark),
    };
    let changed: Vec<_> = read.parts.iter().filter(|part| !is_told(part)).collect();
    let gone: Vec<_> = told
        .keys()
        .filter(|key| read.parts.iter().all(|part| part.key != **key))
        .filter_map(|key| context_gone(key))
        .collect();
    let mut out = String::new();
    if !changed.is_empty() {
        out += if is_first { "" } else { CHANGED };
        out += &join(&read.intro, changed.iter().copied());
    }
    for line in gone {
        out += line;
        out.push('\n');
    }
    if is_first {
        out += &context.texts.gone(&read);
    }
    if quote::units(&out) > max {
        // They come with the next prompt.
        remember(context, &input.session_id, &read, |part| is_told(part));
        return LATER.into();
    }
    if is_first || !out.is_empty() {
        remember(context, &input.session_id, &read, |_| true);
    }
    out
}

fn join<'a>(intro: &str, parts: impl Iterator<Item = &'a ContextPart>) -> String {
    let parts: String = parts.map(|part| part.text.as_str()).collect();
    match parts.is_empty() {
        true => parts,
        false => format!("{intro}{parts}"),
    }
}

/// If this fails, the agent is told once more, which does no harm.
fn remember(
    context: &Context,
    session: &str,
    read: &ContextRead,
    is_told: impl Fn(&ContextPart) -> bool,
) {
    let Some(path) = path(context) else { return };
    let told = read.parts.iter().filter(|part| is_told(part));
    let told = Told {
        claude_session: session.into(),
        marks: told
            .map(|part| (part.key.clone(), part.mark.clone()))
            .collect(),
    };
    if let Ok(json) = serde_json::to_vec(&told) {
        crate::told::write(&path, &json);
    }
}

pub(crate) fn forget(context: &Context) {
    if let Some(path) = path(context) {
        let _ = fs::remove_file(path);
    }
}

/// What a subagent gets, if the Human wants that. It has no memory of its own, so it
/// gets everything, also what is in the system prompt of its agent.
pub(crate) async fn for_subagent(input: &Input, context: &Context) -> Result<Output, AgentError> {
    let read = within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        let me = identify(&mut client, &input.session_id).await?.address;
        read(&mut client, &me, false).await
    })
    .await?;
    let texts = read.parts.iter();
    // What became of proposals is nothing for it.
    let texts = texts.filter(|part| context_gone(&part.key).is_some());
    let text = join(&read.intro, texts);
    Ok(match text.is_empty() || !read.subagents {
        true => Output::default(),
        false => add_context("SubagentStart", &text),
    })
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum WhoseText {
    /// You alone
    Me,
    /// All agents of this room
    Room,
    /// All agents of your Human, in all rooms
    All,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Way {
    /// Below what is there
    Add,
    /// Instead of the whole text
    Replace,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContextProposeArguments {
    /// Whom the text is for
    of: WhoseText,
    way: Way,
    /// What the agents should know or do, up to 4000 characters
    text: String,
    /// Why, for the Human, up to 500 characters
    why: String,
}

impl Caller<'_> {
    pub(crate) async fn context(&mut self) -> Result<String, AgentError> {
        let me = self.identify().await?.address;
        let read = read(&mut self.client, &me, true).await?;
        Ok(match read.parts.is_empty() {
            true => "There are no texts about how you work.\n".into(),
            false => join(&read.intro, read.parts.iter()),
        })
    }

    pub(crate) async fn context_propose(
        &mut self,
        asked: ContextProposeArguments,
    ) -> Result<String, AgentError> {
        let why = asked.why.trim().to_owned();
        if why.is_empty() || why.chars().count() > MAX_CONTEXT_NOTE {
            return Err(AgentError::Arguments(format!(
                "why has to say in 1 to {MAX_CONTEXT_NOTE} characters what the text is good for"
            )));
        }
        let me = self.identify().await?.address;
        let request = Request::Context(ContextAsk::Propose {
            from: Sender::Agent(me.agent.clone()),
            of: match asked.of {
                WhoseText::Me => ContextOf::Agent(me),
                WhoseText::Room => ContextOf::Room,
                WhoseText::All => ContextOf::Global,
            },
            way: match asked.way {
                Way::Add => ContextWay::Add,
                Way::Replace => ContextWay::Replace,
            },
            text: asked.text,
            why,
        });
        match self.client.request(&request).await? {
            Reply::Context(ContextReply::Waits { proposal }) => {
                Ok(format!("Asked, id {}. {WAITS}", ids::short(proposal.id)))
            }
            _ => Err(AgentError::UnexpectedReply),
        }
    }
}

pub(crate) const WAITS: &str = "The text did not change yet: the Human decides in murmur, and you \
    hear their answer on a later turn. Do not ask again, and go on with your work.\n";
