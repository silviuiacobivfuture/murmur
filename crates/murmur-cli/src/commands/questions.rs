//! `murmur questions`: what agents ask the Human.

use murmur_core::{Address, Recipient};
use murmur_proto::{Ask, Choice, DialogReply, Event, Item, Pick, Reply, Request, Sender, Status};

use super::{
    Outcome, finish,
    live::{self, dialog},
    messages::{self, Names},
    overview::Waits,
    when_back,
};
use crate::{
    CliError, Env,
    args::Questions,
    daemon::Daemon,
    error::exit,
    ids::{pick, short},
    look::{Look, Tone},
    table::{cell, column, table},
    text::{clean, count},
};

const LIST: &str = "murmur questions";

pub async fn run(env: &mut Env, command: Option<Questions>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let Some(Questions::Answer { id, answers, notes }) = command else {
        return list(env, &status);
    };
    // An agent must not answer in the Human's name.
    if env.inside_claude {
        return Err(CliError::UnnamedAgent);
    }
    let open = open(&status);
    let item = pick(&id, &open, LIST)?;
    let (agent, request) = match &item.event {
        Event::Dialog(dialog) => {
            // Before the terminal asks, so that nothing is chosen in vain.
            let notes = noted(choices(item).unwrap_or_default().len(), &notes)?;
            let request = with_notes(picked(env, item, &answers)?, notes);
            (dialog.from.clone(), request)
        }
        Event::Question(_) if !notes.is_empty() => return Err(no_note()),
        Event::Question(question) => {
            let to = Address {
                agent: question.from.clone(),
                machine: item.machine.clone(),
            };
            let text = written(env, &question.options, answers)?;
            (question.from.clone(), answer(item, to, text))
        }
        _ => return Err(CliError::UnexpectedReply),
    };
    let to = Address {
        agent,
        machine: item.machine.clone(),
    };
    let done = format!("Answered {to}.{}", when_back(&status, &to.machine));
    let reply = daemon.perform(env, &request).await?;
    finish(env, &reply, &done)
}

/// What Claude asks itself comes first, since it stands still until the answer.
/// Permissions are no questions.
fn open(status: &Status) -> Vec<Item> {
    let asked = status.dialogs.iter().filter(|item| choices(item).is_some());
    asked.chain(&status.questions).cloned().collect()
}

fn choices(item: &Item) -> Option<&[Choice]> {
    match &item.event {
        Event::Dialog(dialog) => match &dialog.ask {
            Ask::Questions(choices) => Some(choices),
            Ask::Permission(_) => None,
        },
        _ => None,
    }
}

/// The answer to what an agent asks through murmur.
fn written(env: &mut Env, options: &[String], answers: Vec<String>) -> Result<String, CliError> {
    let text = match answers.as_slice() {
        [] => env.read_text()?,
        // A number chooses one of the answers offered.
        [text] => match text.trim().parse::<usize>() {
            Ok(n) if n >= 1 => options.get(n - 1).unwrap_or(text).clone(),
            _ => text.clone(),
        },
        _ => return Err(wrong_count(1, answers.len())),
    };
    if text.trim().is_empty() {
        return Err(CliError::NothingToSend);
    }
    Ok(text)
}

/// The answers to what Claude asks itself: one for each question, or chosen on the
/// terminal if none is given.
fn picked(env: &mut Env, item: &Item, answers: &[String]) -> Result<Request, CliError> {
    if answers.is_empty() {
        return dialog(env, item, true);
    }
    let asked = choices(item).unwrap_or_default();
    if asked.len() != answers.len() {
        return Err(wrong_count(asked.len(), answers.len()));
    }
    let picks = asked.iter().zip(answers);
    let picks = picks.map(|(choice, text)| pick_of(choice, text));
    Ok(Request::AnswerDialog {
        dialog: item.id,
        reply: DialogReply::Picks(picks.collect::<Result<_, _>>()?),
    })
}

/// To which question each note belongs.
fn noted(asked: usize, notes: &[String]) -> Result<Vec<(usize, String)>, CliError> {
    let wrong = |message: String| CliError::Usage {
        message,
        fix: format!(
            "Begin the note with the number of its question, from 1 to {asked}, such as \
             `--note \"1=only on weekdays\"`"
        ),
    };
    let mut all: Vec<(usize, String)> = Vec::new();
    for note in notes {
        let numbered = note.split_once('=');
        let numbered =
            numbered.and_then(|(at, text)| Some((at.trim().parse::<usize>().ok()?, text)));
        let (at, text) = match numbered {
            Some((at, text)) if (1..=asked).contains(&at) => (at - 1, text),
            // The only question needs no number, and can have such a text.
            _ if asked == 1 => (0, note.as_str()),
            _ => {
                return Err(wrong(format!(
                    "\"{note}\" does not say which question it is for"
                )));
            }
        };
        if text.trim().is_empty() {
            return Err(CliError::NothingToSend);
        }
        if all.iter().any(|(other, _)| *other == at) {
            return Err(wrong(format!("question {} has two notes", at + 1)));
        }
        all.push((at, text.trim().to_owned()));
    }
    Ok(all)
}

fn with_notes(mut request: Request, notes: Vec<(usize, String)>) -> Request {
    if let Request::AnswerDialog {
        reply: DialogReply::Picks(picks),
        ..
    } = &mut request
    {
        for (at, text) in notes {
            if let Some(pick) = picks.get_mut(at) {
                pick.notes = text;
            }
        }
    }
    request
}

fn no_note() -> CliError {
    CliError::Usage {
        message: "only an answer to a question that Claude asks itself takes a note".into(),
        fix: "Write all of it in the answer".into(),
    }
}

/// Numbers choose what is offered. Everything else is an answer in own words.
fn pick_of(choice: &Choice, text: &str) -> Result<Pick, CliError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(CliError::NothingToSend);
    }
    let numbers: Result<Vec<usize>, _> = text.split(',').map(|part| part.trim().parse()).collect();
    let Ok(mut numbers) = numbers else {
        return Ok(Pick {
            other: text.into(),
            ..Pick::default()
        });
    };
    numbers.sort_unstable();
    numbers.dedup();
    let count = choice.options.len();
    let asked = clean(&choice.text);
    if numbers.iter().any(|number| !(1..=count).contains(number)) {
        return Err(CliError::Usage {
            message: format!("{text} is not one of the choices of \"{asked}\""),
            fix: format!("Give a number from 1 to {count}, or write the answer in words"),
        });
    }
    if numbers.len() > 1 && !choice.several {
        return Err(CliError::Usage {
            message: format!("\"{asked}\" takes only one choice"),
            fix: "Give one number, or write the answer in words".into(),
        });
    }
    let places = numbers.iter().filter_map(|n| u8::try_from(n - 1).ok());
    Ok(Pick {
        options: places.collect(),
        ..Pick::default()
    })
}

fn wrong_count(asked: usize, given: usize) -> CliError {
    let asked = count(asked, "question", "questions");
    let given = count(given, "answer", "answers");
    CliError::Usage {
        message: format!("there is {given} for {asked}"),
        fix: "Give one answer for each question, in their order. Put quotes around an answer \
              with spaces"
            .into(),
    }
}

/// The Human's answer to a question of this agent.
pub fn answer(question: &Item, to: Address, text: String) -> Request {
    Request::Send {
        from: Sender::User,
        to: Recipient::Agent(to),
        text,
        files: vec![],
        reply_to: Some(question.id),
        why: String::new(),
        next: String::new(),
        together: false,
    }
}

fn list(env: &mut Env, status: &Status) -> Outcome {
    let open = open(status);
    if env.json {
        env.print_json(&Reply::Items { items: open })?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = if open.is_empty() {
        "No agent is waiting for an answer from you.".into()
    } else {
        let names = Names::new(status, &open);
        let blocks = open.iter().map(|item| match choices(item) {
            Some(asked) => of_claude(&look, item, asked),
            None => messages::block(&look, &names, item, true),
        });
        let blocks: Vec<_> = blocks.collect();
        let mut hint = String::from("Answer with `murmur questions answer <id> <text or number>`.");
        if open.iter().any(|item| choices(item).is_some()) {
            hint += " Give one answer for each question of Claude, such as `1 2,3 \"own words\"`. \
                     Without answers, the terminal asks you.";
        }
        blocks.join("\n") + "\n" + &look.hint(&hint)
    };
    env.print(&text)?;
    Ok(exit::OK)
}

fn of_claude(look: &Look, item: &Item, asked: &[Choice]) -> String {
    let id = look.paint(Tone::Quiet, &short(item.id));
    let title = look.paint(Tone::Strong, &Waits::Dialog(item).title());
    let since = look.since(item.timestamp.millis);
    format!(
        "{title}  {id}\nIt stands still for {since}.\n\n{}",
        live::choices(look, asked)
    )
}

/// A compact list for other views.
pub fn view(look: &Look, open: &[Item]) -> String {
    let rows: Vec<_> = open
        .iter()
        .filter_map(|item| {
            let Event::Question(question) = &item.event else {
                return None;
            };
            Some(vec![
                cell(Tone::Strong, short(item.id)),
                format!("{}@{}", question.from, item.machine).into(),
                messages::preview(&item.event).into(),
            ])
        })
        .collect();
    let columns = [
        column("ID"),
        column("FROM"),
        column("QUESTION").flexible().optional(1),
    ];
    table(look, &columns, &rows) + &look.hint("Read and answer them with `murmur questions`.")
}
