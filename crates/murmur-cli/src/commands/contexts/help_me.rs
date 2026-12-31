//! `murmur context help-me`: Claude writes a text with the Human, in several turns.
//! Only the Human saves it.

use murmur_proto::{ContextAsk, ContextOf, ContextReply, HelpAsk, HelpTurn, Reply};

use super::{ask_daemon, info, not_yours, save, title};
use crate::{
    CliError, Env,
    commands::{Outcome, changes, finish},
    daemon::Daemon,
    editor::Draft,
    error::exit,
    prompt::Offer,
    talk::or_interrupted,
    text::{clean, clean_lines},
};

const WISH: &str = "What should it say or change? ";

pub async fn run(
    env: &mut Env,
    of: ContextOf,
    wish: Option<String>,
    facts: bool,
    folder: bool,
) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let info = info(env, &mut daemon, of).await?;
    if !info.may_write {
        return Err(not_yours(&info.of));
    }
    let mut wish = match wish {
        Some(wish) => wish,
        None => env.ask_line(WISH, "what you want", "it, after the name of the text")?,
    };
    let by_hand = changes::is_by_hand(env);
    let mut text = info.text().to_owned();
    let mut turns = Vec::new();
    loop {
        let ask = HelpAsk {
            id: format!("cli-{}-{}", std::process::id(), turns.len()),
            of: info.of.clone(),
            text: text.clone(),
            wish: wish.clone(),
            turns: turns.clone(),
            facts,
            folder,
        };
        if !env.json {
            env.busy("Claude writes");
        }
        // The daemon stops Claude when this connection ends.
        let answer = ask_daemon(env, &mut daemon, ContextAsk::Help(ask));
        let ContextReply::Help(help) = or_interrupted(answer).await? else {
            return Err(CliError::UnexpectedReply);
        };
        if env.json {
            env.print_json(&Reply::Context(ContextReply::Help(help)))?;
            return Ok(exit::OK);
        }
        if !by_hand {
            env.note(&clean_lines(&help.note));
            env.note("Nothing is saved.");
            env.write_raw(format!("{}\n", clean_lines(&help.text)).as_bytes())?;
            return Ok(exit::OK);
        }
        let look = env.err_look();
        env.note(&format!(
            "\n{}{}\n\n{}",
            look.heading(&title(&info.of)),
            clean_lines(&help.text),
            look.hint(&clean(&help.note))
        ));
        turns.push(HelpTurn {
            wish,
            text: help.text.clone(),
        });
        text = help.text;
        let offers = [
            Offer::new("Save it", "It counts from the next turn of each agent"),
            Offer::new("Say what to change", "Claude writes it again"),
            Offer::new(
                "Change it yourself first",
                "In your editor, then it is saved",
            ),
            Offer::new("Save nothing", "The text stays as it was"),
        ];
        match env.choose("What now?", &offers, "a terminal")? {
            0 => return save(env, &mut daemon, &info, text).await,
            1 => wish = env.ask_line(WISH, "what you want", "a terminal")?,
            2 => {
                let draft = Draft::write(env, &text)?;
                let text = draft.text()?;
                return match save(env, &mut daemon, &info, text).await {
                    Err(error) => Err(draft.lost(env, error)),
                    saved => saved,
                };
            }
            _ => return finish(env, &Reply::Done, "Nothing is saved."),
        }
    }
}
