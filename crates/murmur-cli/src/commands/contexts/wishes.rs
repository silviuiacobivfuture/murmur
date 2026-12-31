//! Proposals for texts, as `murmur requests` shows and answers them.

use murmur_proto::{
    Author, ContextAsk, ContextEnd, ContextProposal, ContextReply, ContextWay, Reply,
};

use super::{ask_daemon, change, title};
use crate::{
    CliError, Env,
    commands::{Outcome, changes, finish},
    daemon::Daemon,
    editor::Draft,
    ids::short,
    look::{Look, Tone},
    text::{clean, clean_lines, indent},
};

const CARE: &str = "An agent could have written the reason. If you do not want the text yourself, \
                    say no.";

/// Those of the room shown, also what this Human proposed to others.
pub async fn open(env: &mut Env, daemon: &mut Daemon) -> Result<Vec<ContextProposal>, CliError> {
    match ask_daemon(env, daemon, ContextAsk::Proposals).await {
        Ok(ContextReply::Proposals { proposals }) => Ok(proposals),
        // Everything else that waits is still worth showing.
        Ok(_) | Err(CliError::UnexpectedReply | CliError::Client(_)) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

pub fn card(look: &Look, one: &ContextProposal) -> String {
    let id = look.paint(Tone::Strong, &short(one.id));
    let who = match (&one.human, &one.by) {
        (Some(human), _) => clean(human.as_str()),
        (None, Author::Agent(agent)) => format!("{agent}@{}", one.machine),
        (None, _) => format!("You, on {}", one.machine),
    };
    let what = match one.way {
        ContextWay::Add => "wants to add to",
        ContextWay::Replace => "wants to replace",
    };
    let name = title(&one.of);
    let name = name.replacen("The", "the", 1);
    let mut out = format!("{id} {who} {what} {name}, {}\n", look.time(one.at));
    let mut part = |head: &str, text: &str| {
        if !text.trim().is_empty() {
            out += &format!("  {}\n", look.paint(Tone::Quiet, head));
            out += &indent(&clean_lines(text), 4, look.width);
        }
    };
    part("The proposal:", &one.text);
    part("Why:", &one.why);
    if let Some(answer) = &one.answer {
        let said = match answer.how {
            ContextEnd::Accepted => "Accepted.",
            ContextEnd::Changed => "Accepted, with another text.",
            ContextEnd::Refused => "Refused.",
            ContextEnd::Withdrawn | ContextEnd::Seen => "Withdrawn.",
        };
        part("The answer:", &format!("{said} {}", answer.note));
        return out;
    }
    if one.is_yours {
        part("The text of now:", one.now.as_deref().unwrap_or_default());
        part(
            "The whole text after a yes:",
            one.result.as_deref().unwrap_or_default(),
        );
    }
    out
}

pub async fn accept(
    env: &mut Env,
    daemon: &mut Daemon,
    mut one: ContextProposal,
    edit: bool,
    note: Option<String>,
) -> Outcome {
    changes::by_hand(env)?;
    if !one.is_yours || one.answer.is_some() {
        return Err(not_waiting(&one));
    }
    let note = note.unwrap_or_default();
    loop {
        let look = env.err_look();
        env.note(&card(&look, &one));
        env.note(CARE);
        let result = one.result.clone().unwrap_or_default();
        let draft = edit.then(|| Draft::write(env, &result)).transpose()?;
        let text = draft.as_ref().map(Draft::text).transpose()?;
        let text = text.filter(|text| text != result.trim());
        if let Some(text) = &text {
            env.note(&format!("The whole text is then:\n{}", clean_lines(text)));
        }
        env.confirm_with("Write this text?", false)?;
        let ask = ContextAsk::Accept {
            id: one.id,
            over: one.over.clone(),
            text,
            note: note.clone(),
        };
        let done = format!("{} changed.", title(&one.of));
        let error = match change(env, daemon, ask, &done).await {
            Ok(code) => return Ok(code),
            Err(error) => error,
        };
        let error = match draft {
            Some(draft) => draft.lost(env, error),
            None => error,
        };
        if changes::code(&error) != "context.changed" {
            return Err(error);
        }
        env.note("The text changed since you looked. This is what would happen now.");
        let mut all = open(env, daemon).await?.into_iter();
        let again = all.find(|other| other.id == one.id && other.answer.is_none());
        one = again.ok_or(error)?;
    }
}

pub async fn refuse(
    env: &mut Env,
    daemon: &mut Daemon,
    one: &ContextProposal,
    note: Option<String>,
) -> Outcome {
    if !one.is_yours || one.answer.is_some() {
        return Err(not_waiting(one));
    }
    let ask = ContextAsk::Refuse {
        id: one.id,
        note: note.unwrap_or_default(),
    };
    let done = format!("Refused {}. The text stays as it is.", short(one.id));
    change(env, daemon, ask, &done).await
}

/// Takes back an own proposal, or puts away the answer to it.
pub async fn withdraw(env: &mut Env, daemon: &mut Daemon, one: &ContextProposal) -> Outcome {
    let (id, name) = (one.id, short(one.id));
    let (ask, done) = match one.answer {
        Some(_) => (ContextAsk::Seen { id }, format!("Put away {name}.")),
        None => (
            ContextAsk::Withdraw { id },
            format!("Withdrew {name}. The text stays as it is."),
        ),
    };
    let reply = daemon
        .perform(env, &murmur_proto::Request::Context(ask))
        .await?;
    debug_assert!(matches!(reply, Reply::Done));
    finish(env, &reply, &done)
}

fn not_waiting(one: &ContextProposal) -> CliError {
    let id = short(one.id);
    match one.answer {
        Some(_) => CliError::Usage {
            message: "this proposal has its answer".into(),
            fix: format!("run `murmur requests withdraw {id}` to put it away"),
        },
        None => CliError::Usage {
            message: "another Human decides about this proposal".into(),
            fix: format!("wait, or run `murmur requests withdraw {id}` to take it back"),
        },
    }
}
