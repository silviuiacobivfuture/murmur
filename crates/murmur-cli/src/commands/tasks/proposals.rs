//! `murmur tasks proposals` and `answer`: what agents propose that do not lead. The lead
//! answers, and the Human can do it in its place.

use murmur_proto::{Judged, Proposal, Reply, Request, Sender, Status, TaskAct, TaskAsk};

use super::{act::words, key};
use crate::{
    CliError, Env,
    args::AnswerWord,
    commands::{Outcome, changes::by_hand, finish},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::{clean, clean_lines, indent},
};

impl From<AnswerWord> for Judged {
    fn from(word: AnswerWord) -> Self {
        match word {
            AnswerWord::Added => Self::Added,
            AnswerWord::Changed => Self::Changed,
            AnswerWord::Joined => Self::Joined,
            AnswerWord::Refused => Self::Refused,
        }
    }
}

/// One after the other, with who proposed it and what became of it.
pub fn section(look: &Look, all: &[Proposal]) -> String {
    if all.is_empty() {
        return String::new();
    }
    let mut text = look.heading("Proposals of agents");
    for one in all {
        let by = one.by.as_ref().map(ToString::to_string);
        let by = by.unwrap_or_else(|| "an agent that left".into());
        let what = match &one.about {
            Some(task) => format!("another text for {}", clean(task)),
            None => "a new task".into(),
        };
        let state = match &one.answer {
            None => format!("waits for the lead since {}", look.time(one.at)),
            Some(answer) => {
                let note = clean(&answer.note);
                let note = if note.is_empty() {
                    note
                } else {
                    format!(": {note}")
                };
                format!("it {}{note}", clean(&answer.words()))
            }
        };
        text += &format!(
            "  {}  {}\n    {by} proposes {what}, {state}\n",
            look.paint(Tone::Code, &clean(&one.key)),
            look.paint(Tone::Strong, &clean(&one.title)),
        );
    }
    text
}

pub async fn list(env: &mut Env, all: bool) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let ask = Request::Task(TaskAsk::List {
        project: None,
        closed: all,
    });
    let Reply::Tasks(list) = daemon.request(env, &ask).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&serde_json::json!({ "proposals": list.proposals }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = match list.proposals.as_slice() {
        [] => {
            "No proposals wait. Agents that do not lead propose tasks, and the lead answers.".into()
        }
        all => {
            let mut text = section(&look, all);
            for one in all {
                text += &format!("\n{}\n", look.paint(Tone::Code, &clean(&one.key)));
                text += &indent(&clean_lines(&one.text), 2, None);
                text += "\n";
            }
            text + &look.hint(
                "`murmur tasks answer <proposal> added` makes a task of one, and `refused` says \
                 no. Else the lead answers.",
            )
        }
    };
    env.print(&text)?;
    Ok(exit::OK)
}

/// By hand only, as all that changes tasks.
pub async fn answer(
    env: &mut Env,
    (proposal, answer): (String, AnswerWord),
    task: Option<String>,
    why: Option<String>,
) -> Outcome {
    by_hand(env)?;
    let mut daemon = Daemon::connect(env).await?;
    let status: Status = daemon.status().await?;
    let note = match answer {
        AnswerWord::Refused => words(env, why, "Why not?")?,
        _ => why.unwrap_or_default(),
    };
    let task = match (answer, task) {
        (AnswerWord::Joined, None) => {
            return Err(CliError::Usage {
                message: "it does not say with which task the proposal is joined".into(),
                fix: "add the key of that task, such as `murmur tasks answer 1a2b3c4d joined SHOP-12`"
                    .into(),
            });
        }
        (_, task) => task.map(|task| key(&status, &task)),
    };
    let act = TaskAct::Judge {
        proposal: proposal.trim().to_owned(),
        verdict: answer.into(),
        task,
        note,
    };
    let ask = Request::Task(TaskAsk::Act {
        from: Sender::User,
        act,
        // The Human saw it, and decides.
        sure: true,
    });
    let done = match daemon.perform(env, &ask).await? {
        Reply::Task(task) => format!("Answered. The task is {}.", clean(&task.info.key)),
        _ => "Answered. murmur tells the agent that proposed it.".into(),
    };
    finish(env, &Reply::Done, &done)
}
