//! The end of a turn, for an agent that has a task open. It is reminded once to
//! say how the task stands, so that "In work" is always true.
//!
//! Claude Code starts both `Stop` hooks at the same time and waits only for this
//! one. The other waits in the background for messages, and nothing that it does
//! can undo a block. Both orders are safe:
//!
//! - It gets a message first: Claude reads the message and the reminder.
//! - This one blocks first: the other goes on waiting while Claude works. The next
//!   end of a turn starts a new one, which replaces it at the daemon.
//!
//! Either way the last thing that the daemon hears is that the agent works.

use std::time::Duration;

use murmur_client::Client;
use murmur_core::Address;
use murmur_proto::{Check, LimitKind, Mark, Status, TaskInfo, TaskState, TurnEnd};
use serde_json::{Value, json};

use crate::{
    AgentError, Context, Output, context::within, frame, hook::Input, identity::identify,
    transcript, woken,
};

/// For each of its up to three talks with the daemon. Together with the start of
/// the process they have to fit into the 5 seconds of hooks.json.
const LIMIT: Duration = Duration::from_millis(1_200);

/// What Claude Code says about the end of a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// Something runs in the background or is scheduled, and wakes it later.
    Later,
    /// A hook held it back before, murmur's or another one.
    Again,
    /// Versions that do not say whether something still runs.
    Unknown,
    Plain,
}

/// `was_woken`: murmur began this turn, which Claude Code reports as a hook that was
/// active, though nothing held the agent back.
fn end(input: &Input, was_woken: bool) -> End {
    let is_some = |list: &Value| list.as_array().map(|list| !list.is_empty());
    let (tasks, crons) = (
        is_some(&input.background_tasks),
        is_some(&input.session_crons),
    );
    if tasks == Some(true) || crons == Some(true) {
        End::Later
    } else if input.stop_hook_active == Value::Bool(true) && !was_woken {
        End::Again
    } else if tasks.is_none() {
        End::Unknown
    } else {
        End::Plain
    }
}

pub(crate) async fn stop(input: &Input, context: &Context) -> Result<Output, AgentError> {
    let end = end(input, woken::take(context, &input.session_id));
    // The hook that waits may get a message, and what it reports has to come after
    // this. So this is reported before anything is looked up, except by an agent
    // that was held back: then the other one gives it time, see `wait`.
    let first = match end {
        End::Later => input.ended(Some(TurnEnd::Later)),
        End::Again => {
            // Never held back twice in a row, so it cannot go round in circles.
            let is_open = open_task(input, context)
                .await
                .is_ok_and(|task| task.is_some());
            input.ended(is_open.then_some(TurnEnd::Silent))
        }
        End::Unknown | End::Plain => input.ended(None),
    };
    let mut client = within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        client.request(&first).await?;
        Ok(client)
    })
    .await?;
    let mut reminder = match end {
        End::Plain => open_task(input, context).await.unwrap_or_default(),
        _ => None,
    };
    if reminder.is_some() {
        let works = input.turn(true, false, None);
        let told = within(LIMIT, async { Ok(client.request(&works).await?) }).await;
        // Then it would work while all see it at rest.
        reminder = reminder.filter(|_| told.is_ok());
    }
    transcript::tell(&mut client, input).await;
    Ok(reminder.map_or_else(Output::default, |reason| hold_back(&reason)))
}

/// The reminder about the open task of this agent, if it has one.
async fn open_task(input: &Input, context: &Context) -> Result<Option<String>, AgentError> {
    within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        let me = identify(&mut client, &input.session_id).await?;
        Ok(reminder(&me.status, &me.address))
    })
    .await
}

pub(crate) fn hold_back(reason: &str) -> Output {
    let output = json!({ "decision": "block", "reason": reason });
    Output {
        stdout: format!("{output}\n"),
        ..Output::default()
    }
}

/// Whether nobody knows yet why a task does not go on.
fn is_unexplained(task: &TaskInfo) -> bool {
    task.marks.iter().all(|mark| match mark {
        Mark::AgentAway | Mark::Error { .. } | Mark::Refused { .. } => true,
        Mark::Waits { .. }
        | Mark::AsksYou
        | Mark::NeedsYes
        | Mark::Foreign
        | Mark::Rewritten
        | Mark::Silent
        | Mark::Interrupted
        | Mark::NeedsFinish => false,
    })
}

/// Whether the Human limits it, and it has to rest now.
fn is_at_limit(status: &Status, me: &Address) -> bool {
    let machine = status.machines.iter().find(|one| one.name == me.machine);
    let facts = machine.and_then(|machine| machine.facts.as_ref());
    let limits = facts.and_then(|facts| facts.limits.get(&me.agent));
    let reached = limits.and_then(|limits| limits.reached.as_ref());
    reached.is_some_and(|reached| reached.limit != LimitKind::AtOnce)
}

/// Names the task only by its key: its title was written by others.
pub(crate) fn reminder(status: &Status, me: &Address) -> Option<String> {
    if is_at_limit(status, me) {
        return None;
    }
    let reminds = |task: &&TaskInfo| {
        let rules = status.settings.rules_at(task);
        rules.has(Check::Reminders) && is_unexplained(task)
    };
    let mut tasks = status.tasks.iter().filter(reminds);
    // Who may not test now waits until murmur says that it may.
    let may_test = |task: &TaskInfo| {
        let pace = status.settings.pace_of(&task.project);
        pace.is_none_or(|pace| pace.may_test(me).is_yes())
    };
    let works = |task: &&TaskInfo| {
        let rests = task.place.time.written.is_some() && !may_test(task);
        task.state == TaskState::InWork && task.worker.as_ref() == Some(me) && !rests
    };
    let reviews =
        |task: &&TaskInfo| task.state == TaskState::Review && task.reviewer.as_ref() == Some(me);
    let end = "murmur reminds you only once.";
    if let Some(task) = tasks.clone().find(works) {
        let key = frame::key(&task.key);
        return Some(format!(
            "The task {key} is still \"In work\", and it is yours. Say how it stands with \
             murmur's tool task_move: `finished` with what is possible now and how you checked \
             it, `written` if you may not test now, `waiting` with what for, or `cannot` with the reason. If there is more to do, \
             go on with it. {end}"
        ));
    }
    let task = tasks.find(|task| reviews(task) && may_test(task))?;
    let key = frame::key(&task.key);
    Some(format!(
        "The task {key} waits for your review. Try the real result yourself, then call murmur's \
         tool task_move: `accept`, or `give_back` with what is missing. If you cannot do it now, \
         say `waiting` with what for. {end}"
    ))
}
