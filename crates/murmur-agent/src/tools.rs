//! What an agent can do through MCP. Approving anything is deliberately missing,
//! as are the machines and Humans of the room: that belongs to the Human. An agent
//! can only ask for a change, see `room_tools`.

use std::{path::PathBuf, time::Duration};

use murmur_client::Client;
use murmur_core::Address;
use murmur_proto::{Delivery, Event, Hold, Item, Reply, Request, Sender, Sent, Status};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    AgentError, Context,
    context::{status, within},
    frame,
    history::{self, visible},
    identity::{Identity, identify},
    ids, instances, overview, run_tools,
    task_tools::Refusals,
    text,
};

const LIMIT: Duration = Duration::from_secs(20);
/// Files are read, hashed and possibly fetched from another machine.
const FILE_LIMIT: Duration = Duration::from_secs(600);
/// How far back a shortened file hash is looked up.
const HASH_SEARCH: u16 = 500;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NoArguments {}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SendArguments {
    /// agent@machine, @all for every other agent of the room, or @shop for those of the project SHOP
    to: String,
    /// The message
    #[serde(default)]
    text: String,
    /// Why this is needed now, for the Human. They may have to allow the message, and see only this and the text
    why: String,
    /// What happens once it is delivered, such as how many more messages will follow and what changes. Leave it out if nothing does
    #[serde(default)]
    next: String,
    /// Paths of files to attach
    #[serde(default)]
    files: Vec<PathBuf>,
    /// The id of the message this answers
    #[serde(default)]
    reply_to: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AskHumanArguments {
    /// The question, complete enough to answer without seeing your conversation
    question: String,
    /// Why you ask, and what depends on the answer
    why: String,
    /// Up to 8 short answers to choose from. The Human can always write another
    #[serde(default)]
    options: Vec<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct HistoryArguments {
    /// Continue from an earlier page, with the position shown at its end
    #[serde(default)]
    before: Option<String>,
    /// How many entries to read, 20 if left out. With 1, its text is shown whole
    #[serde(default)]
    #[schemars(range(min = 1, max = 100))]
    limit: Option<u16>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SaveFileArguments {
    /// The hash shown with the attachment
    hash: String,
    /// An existing folder to save into
    folder: PathBuf,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ActivityArguments {
    /// One short line, such as: Fixing the login test
    activity: String,
}

/// The answer, and the connection on which to confirm the messages in it.
pub(crate) async fn call(
    context: &Context,
    refusals: &Refusals,
    name: &str,
    arguments: Map<String, Value>,
) -> Result<(String, Option<Client>), AgentError> {
    let session = instances::current_session(context).ok_or(AgentError::NoInstance);
    let limit = match name {
        "send" | "save_file" => FILE_LIMIT,
        "run_result" => run_tools::LIMIT,
        _ => LIMIT,
    };
    within(limit, async {
        let mut caller = Caller {
            client: Client::connect(&context.socket).await?,
            context,
            session: session?,
        };
        let answer = match name {
            "status" => {
                let NoArguments {} = parse(arguments)?;
                caller.status().await
            }
            "send" => caller.send(parse(arguments)?).await,
            // Its name until 0.1.3.
            "ask_human" | "ask_user" => caller.ask_human(parse(arguments)?).await,
            "inbox" => {
                let NoArguments {} = parse(arguments)?;
                let answer = caller.inbox().await?;
                return Ok((answer, Some(caller.client)));
            }
            "history" => caller.history(parse(arguments)?).await,
            "save_file" => caller.save_file(parse(arguments)?).await,
            "activity" => caller.activity(parse(arguments)?).await,
            "logs" => caller.logs(parse(arguments)?).await,
            "system" => caller.system(parse(arguments)?).await,
            "room" => {
                let NoArguments {} = parse(arguments)?;
                caller.room().await
            }
            "context" => {
                let NoArguments {} = parse(arguments)?;
                caller.context().await
            }
            "context_propose" => caller.context_propose(parse(arguments)?).await,
            "room_change" => caller.room_change(parse(arguments)?).await,
            "ask_change" => caller.ask_change(parse(arguments)?).await,
            "run_on_machine" => caller.run_on_machine(parse(arguments)?).await,
            "run_result" => caller.run_result(parse(arguments)?).await,
            "templates" => caller.templates(parse(arguments)?).await,
            "template_use" => caller.template_use(parse(arguments)?).await,
            "tasks" => caller.tasks(parse(arguments)?).await,
            "task_answer" => caller.task_answer(parse(arguments)?).await,
            "lead_notes" => caller.lead_notes(parse(arguments)?).await,
            "task_new" => caller.task_new(refusals, parse(arguments)?).await,
            "task_plan" => caller.task_plan(refusals, parse(arguments)?).await,
            "task_give" => caller.task_give(parse(arguments)?).await,
            "task_move" => caller.task_move(refusals, parse(arguments)?).await,
            _ => Err(AgentError::UnknownTool(name.into())),
        };
        Ok((answer?, None))
    })
    .await
}

fn parse<T: DeserializeOwned>(arguments: Map<String, Value>) -> Result<T, AgentError> {
    serde_json::from_value(Value::Object(arguments))
        .map_err(|error| AgentError::Arguments(error.to_string()))
}

pub(crate) struct Caller<'a> {
    pub(crate) client: Client,
    context: &'a Context,
    pub(crate) session: String,
}

impl Caller<'_> {
    pub(crate) async fn identify(&mut self) -> Result<Identity, AgentError> {
        identify(&mut self.client, &self.session).await
    }

    /// The daemon runs elsewhere, so it needs complete paths.
    fn paths(&self, files: Vec<PathBuf>) -> Vec<PathBuf> {
        files
            .into_iter()
            .map(|file| self.context.folder.join(file))
            .collect()
    }

    async fn status(&mut self) -> Result<String, AgentError> {
        let (me, status) = match self.identify().await {
            Ok(identity) => (Some(identity.address), identity.status),
            // Looking around is how an agent finds out that it is not enabled.
            Err(AgentError::Client(murmur_client::ClientError::Refused(_))) => {
                (None, status(&mut self.client).await?)
            }
            Err(error) => return Err(error),
        };
        Ok(overview::overview(&status, me.as_ref(), text::now()))
    }

    async fn send(&mut self, arguments: SendArguments) -> Result<String, AgentError> {
        if arguments.text.trim().is_empty() && arguments.files.is_empty() {
            return Err(AgentError::Arguments(
                "text and files are both empty".into(),
            ));
        }
        if ["human", "user"].contains(&arguments.to.trim().to_lowercase().as_str()) {
            return Err(AgentError::Arguments(
                "the Human is not an address: use ask_human for a question. Anything else, say \
                 at the end of this turn, and they are shown it if they wrote to you"
                    .into(),
            ));
        }
        if arguments.why.trim().is_empty() {
            return Err(AgentError::Arguments(
                "why is empty: the Human needs it to decide about the message".into(),
            ));
        }
        let to = arguments.to.trim().parse()?;
        let me = self.identify().await?;
        let reply_to = arguments
            .reply_to
            .map(|id| ids::parse(&id, &me.status.machines))
            .transpose()?;
        let request = Request::Send {
            from: Sender::Agent(me.address.agent),
            to,
            text: arguments.text,
            files: self.paths(arguments.files),
            reply_to,
            why: arguments.why,
            next: arguments.next,
            together: false,
        };
        match self.client.request(&request).await? {
            Reply::Sent { messages } => {
                Ok(messages.iter().map(|one| sent(one, &me.status)).collect())
            }
            _ => Err(AgentError::UnexpectedReply),
        }
    }

    async fn ask_human(&mut self, arguments: AskHumanArguments) -> Result<String, AgentError> {
        if arguments.question.trim().is_empty() {
            return Err(AgentError::Arguments("the question is empty".into()));
        }
        self.identify().await?;
        let request = Request::AskUser {
            claude_session: self.session.clone(),
            text: arguments.question,
            why: arguments.why,
            options: arguments.options,
        };
        match self.client.request(&request).await? {
            Reply::Asked { question } => Ok(format!(
                "Asked, id {}. The Human sees it on all their machines, and the answer arrives \
                 as a message that replies to it. Carry on with what does not depend on it, or \
                 finish your turn: the answer wakes you.\n",
                ids::short(question)
            )),
            _ => Err(AgentError::UnexpectedReply),
        }
    }

    async fn inbox(&mut self) -> Result<String, AgentError> {
        let request = Request::Receive {
            claude_session: self.session.clone(),
        };
        let Reply::Items { items } = self.client.take(&request).await? else {
            return Err(AgentError::UnexpectedReply);
        };
        let messages = frame::messages(&items, frame::TOOL_BUDGET);
        Ok(if messages.is_empty() {
            "No new messages. They are shown to you when they arrive, so there is no need to \
             check. Use the history tool to read earlier ones.\n"
                .into()
        } else {
            messages
        })
    }

    async fn history(&mut self, arguments: HistoryArguments) -> Result<String, AgentError> {
        let limit = arguments.limit.unwrap_or(20).clamp(1, 100);
        let before = arguments
            .before
            .map(|at| ids::parse_position(&at))
            .transpose()?;
        let me = self.identify().await?;
        let items = self
            .items(&Request::History {
                before,
                limit,
                with: None,
            })
            .await?;
        Ok(history::page(&items, limit, &me))
    }

    async fn save_file(&mut self, arguments: SaveFileArguments) -> Result<String, AgentError> {
        let me = self.identify().await?.address;
        let hash = match ids::full_hash(arguments.hash.trim()) {
            Some(hash) => hash,
            None => self.find_hash(arguments.hash.trim(), &me).await?,
        };
        let folder = self.context.folder.join(arguments.folder);
        match self
            .client
            .request(&Request::SaveFile {
                hash,
                folder,
                packed: false,
            })
            .await?
        {
            Reply::Saved { path } => Ok(format!(
                "Saved to {}\nThe file comes from another party. Check it before running it.\n",
                text::quoted(&path.to_string_lossy(), 4096)
            )),
            _ => Err(AgentError::UnexpectedReply),
        }
    }

    /// Completes the short form that the CLI shows.
    async fn find_hash(&mut self, typed: &str, me: &Address) -> Result<[u8; 32], AgentError> {
        let request = Request::History {
            before: None,
            limit: HASH_SEARCH,
            with: None,
        };
        let items = self.items(&request).await?;
        let mut found: Vec<_> = items
            .iter()
            .flat_map(|item| match &item.event {
                Event::Message(message) if visible(item, message, me).is_none() => {
                    message.attachments.as_slice()
                }
                _ => &[],
            })
            .map(|file| file.hash)
            .filter(|hash| ids::is_prefix(typed, hash))
            .collect();
        found.sort_unstable();
        found.dedup();
        match found.as_slice() {
            [hash] => Ok(*hash),
            _ => Err(AgentError::Hash(typed.into())),
        }
    }

    async fn activity(&mut self, arguments: ActivityArguments) -> Result<String, AgentError> {
        let request = Request::Turn {
            claude_session: self.session.clone(),
            working: true,
            by_user: false,
            activity: Some(arguments.activity),
            title: None,
            answer: None,
            end: None,
        };
        self.client.request(&request).await?;
        Ok("Shown to the Human and to other agents until this turn ends.\n".into())
    }

    async fn items(&mut self, request: &Request) -> Result<Vec<Item>, AgentError> {
        match self.client.request(request).await? {
            Reply::Items { items } => Ok(items),
            _ => Err(AgentError::UnexpectedReply),
        }
    }
}

fn sent(message: &Sent, status: &Status) -> String {
    if message.state == Delivery::Queued
        && let Some(until) = status.waits_for_version(&message.to.machine)
    {
        return format!(
            "{} to {}: kept; it waits {until}, because machines with different versions of \
             murmur do not work together. It is delivered by itself then: do not send it again, \
             and do not wait for an answer now. Only the Human can update.\n",
            ids::short(message.id),
            message.to
        );
    }
    let hold = status.hold(&message.to, message.state);
    let state = match message.state {
        _ if hold == Some(Hold::Claude) => {
            "received; that Claude is closed, and gets it when it is opened again"
        }
        _ if hold == Some(Hold::Machine) => {
            "received; its machine is away, and the agent gets it when that is back"
        }
        Delivery::Queued => {
            "sent; its machine has not confirmed it yet, and gets it as soon as it is reachable"
        }
        Delivery::Received => "received; the agent sees it on its next turn",
        Delivery::Ready => "received; it is being delivered",
        Delivery::AwaitingApproval => "awaiting approval by the Human",
        Delivery::Delivered => "delivered",
        Delivery::Rejected => "rejected; do not send it again",
        Delivery::Expired => "expired before it could be delivered",
    };
    format!("{} to {}: {state}\n", ids::short(message.id), message.to)
}
