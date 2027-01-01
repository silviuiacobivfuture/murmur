//! The Human's answers in the live view. They ask for the PIN and are refused
//! inside Claude Code, as with the commands.

use murmur_client::ClientError;
use murmur_core::Address;
use murmur_proto::{Ask, Choice, DialogReply, Event, Item, Pick, Request};

use super::{Model, detail, told};
use crate::{
    CliError, Env,
    commands::{
        changes,
        overview::{Target, Waits},
        questions, requests, tasks, when_back,
    },
    daemon::{Daemon, this_machine},
    prompt::Offer,
    text::{clean, clean_lines},
};

/// Asks what is still needed and sends the answer. Returns what to say about it.
pub async fn ask(
    env: &mut Env,
    daemon: &mut Daemon,
    model: &Model,
    at: &Target,
    allow: bool,
) -> Option<String> {
    let waits = model.waits(at)?;
    if env.inside_claude {
        return Some("Only you can answer this, in a terminal outside Claude Code.".into());
    }
    // Shows all of the task first, since only its title is known here.
    if let Waits::Task(task, wish) = waits {
        let answered = tasks::answer(env, daemon, (task, wish), allow, None).await;
        return Some(match answered {
            Ok(done) => format!("✓ {done}"),
            Err(error) => failed(error),
        });
    }
    let result = match request(env, model, waits, allow) {
        Ok(request) => {
            let sent = daemon.perform(env, &request).await;
            sent.map(|_| ())
        }
        Err(error) => Err(error),
    };
    let done = match (waits, allow) {
        (Waits::Role(_), true) => "Accepted",
        (Waits::Role(request), false) if !request.is_side => "Withdrawn",
        (Waits::Role(_) | Waits::Change(..), false) => "Refused",
        (Waits::Question(_) | Waits::Dialog(_), true) if !waits.is_yes_or_no() => "Answered",
        (_, true) => "Allowed",
        (_, false) => "Denied",
    };
    Some(match result {
        Ok(()) => {
            let later = match waits {
                Waits::Approval(item) => match &item.event {
                    Event::Message(message) => when_back(&model.status, &message.to.machine),
                    _ => String::new(),
                },
                Waits::Question(item) | Waits::Dialog(item) => {
                    when_back(&model.status, &item.machine)
                }
                Waits::Role(request) if allow => {
                    // Told first, since only the beginning may fit.
                    let own = this_machine(&model.status);
                    return Some(format!("✓ {}", requests::accepted(request, own)));
                }
                Waits::Role(_) | Waits::Change(..) | Waits::Task(..) => String::new(),
            };
            format!("✓ {done}: {}.{later}", waits.title())
        }
        Err(error) => failed(error),
    })
}

fn failed(error: CliError) -> String {
    match error {
        CliError::Interrupted | CliError::Declined => "Nothing was sent. It still waits.".into(),
        CliError::Client(ClientError::Refused(failure)) => format!("✗ {}", told(&failure)),
        error => format!("✗ {}", told(&error.failure())),
    }
}

/// Shows it once more in short, and asks for the rest.
fn request(env: &mut Env, model: &Model, waits: Waits, allow: bool) -> Result<Request, CliError> {
    env.note(&format!("{}\n", waits.title()));
    match waits {
        Waits::Approval(item) => {
            let question = match allow {
                true => "Allow it. A note for the agent, or only Enter",
                false => "Deny it. A reason for the sender, or only Enter",
            };
            Ok(Request::Decide {
                message: item.id,
                allow,
                note: env.ask_line(&format!("{question}: "), "a note", "a terminal")?,
            })
        }
        Waits::Question(item) => question(env, item),
        Waits::Dialog(item) => dialog(env, item, allow),
        Waits::Role(request) => {
            let id = request.id;
            if !allow && !request.is_side {
                return Ok(Request::CancelRole { id });
            }
            if allow {
                env.confirm_with("Accept it for this machine?", false)?;
            }
            Ok(Request::AnswerRole { id, allow })
        }
        Waits::Change(change, _) => {
            changes::by_hand(env)?;
            if allow {
                let text = detail::waiting(&env.err_look(), &model.status, waits);
                env.note(&text);
                if let Some(blocked) = &change.blocked {
                    return Err(CliError::Client(ClientError::Refused(blocked.clone())));
                }
                env.confirm_with("Change this?", false)?;
            }
            Ok(changes::answer(change, allow))
        }
        // Answered before this.
        Waits::Task(..) => Err(CliError::UnexpectedReply),
    }
}

const OTHER: &str = "Something else";

fn own_words(env: &mut Env, question: &str) -> Result<String, CliError> {
    loop {
        let text = env.ask_line(&format!("{question}: "), "your answer", "a terminal")?;
        if !text.is_empty() {
            return Ok(text);
        }
        env.note("Please write an answer, or stop with Escape or Ctrl+C.");
    }
}

fn question(env: &mut Env, item: &Item) -> Result<Request, CliError> {
    let Event::Question(asked) = &item.event else {
        return Err(CliError::UnexpectedReply);
    };
    let to = Address {
        agent: asked.from.clone(),
        machine: item.machine.clone(),
    };
    let text = clean_lines(&asked.text);
    if asked.options.is_empty() {
        let answer = own_words(env, &text)?;
        return Ok(questions::answer(item, to, answer));
    }
    let options = asked.options.iter();
    let mut offers: Vec<_> = options.map(|it| Offer::new(clean(it), "")).collect();
    offers.push(Offer::new(OTHER, "Write an answer of your own."));
    let place = env.choose(&text, &offers, "a terminal")?;
    let answer = match asked.options.get(place) {
        Some(option) => option.clone(),
        None => own_words(env, "Your answer")?,
    };
    Ok(questions::answer(item, to, answer))
}

/// Asks on the terminal for each choice of a dialog of Claude.
pub fn dialog(env: &mut Env, item: &Item, allow: bool) -> Result<Request, CliError> {
    let Event::Dialog(dialog) = &item.event else {
        return Err(CliError::UnexpectedReply);
    };
    let reply = match &dialog.ask {
        Ask::Permission(asked) => {
            let warnings = detail::warnings(asked);
            for warning in &warnings {
                env.note(&format!("! {warning}"));
            }
            if allow {
                // What cannot be judged must not be the obvious choice.
                env.confirm_with("Allow it this one time?", warnings.is_empty())?;
            }
            DialogReply::Allow(allow)
        }
        Ask::Questions(choices) => {
            let picks = choices.iter().map(|choice| pick(env, choice));
            DialogReply::Picks(picks.collect::<Result<_, _>>()?)
        }
    };
    Ok(Request::AnswerDialog {
        dialog: item.id,
        reply,
    })
}

fn pick(env: &mut Env, choice: &Choice) -> Result<Pick, CliError> {
    let options = choice.options.iter();
    let mut offers: Vec<_> = options
        .map(|it| Offer::new(clean(&it.label), clean(&it.description)))
        .collect();
    offers.push(Offer::new(OTHER, "Write an answer of your own."));
    let question = clean_lines(&choice.text);
    let places = env.choose_from(&question, &offers, choice.several, "a terminal")?;
    let count = choice.options.len();
    let other = match places.contains(&count) {
        true => own_words(env, "Your answer")?,
        false => String::new(),
    };
    let options = places.into_iter().filter(|place| *place < count);
    Ok(Pick {
        options: options
            .filter_map(|place| u8::try_from(place).ok())
            .collect(),
        other,
        notes: String::new(),
    })
}
