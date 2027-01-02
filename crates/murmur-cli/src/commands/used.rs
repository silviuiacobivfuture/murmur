//! `murmur used`: tokens, how full each context is, and what Claude Code estimates that it
//! cost. murmur works out no price itself.

use murmur_proto::{ContextUse, LimitAsk, MONEY_NOTE, Reply, Request, Spending, USED_SOURCE, Used};

use super::{NO_ROOM, Outcome, finish};
use crate::{
    CliError, Env,
    daemon::Daemon,
    error::exit,
    look::Look,
    text::{clean, indent},
};

pub async fn run(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    if daemon.status().await?.room.is_none() {
        return finish(env, &Reply::Done, NO_ROOM);
    }
    let ask = Request::Limits(LimitAsk::Used);
    let Reply::Used(used) = daemon.request(env, &ask).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&used)?;
        return Ok(exit::OK);
    }
    let text = shown(&env.look(), &used);
    env.print(&text)?;
    Ok(exit::OK)
}

fn one(look: &Look, name: &str, used: &Spending, context: Option<&ContextUse>) -> String {
    let mut text = indent(&format!("{}: {}", clean(name), used.words()), 2, look.width);
    if let Some(context) = context {
        let words = format!("Context: {}", context.words());
        text += &indent(words.trim_end_matches('.'), 4, look.width);
    }
    if used.cost.is_some() {
        text += &indent(&used.cost_words(), 4, look.width);
    }
    text
}

fn shown(look: &Look, used: &Used) -> String {
    let mut text = look.heading("This room");
    text += &one(look, "All", &used.room, None);
    if used.room.since > 0 {
        let since = format!("Counted since {}.", look.time(used.room.since));
        text += &indent(&since, 2, look.width);
    }
    if !used.agents.is_empty() {
        text += &look.heading("Agents");
    }
    for agent in &used.agents {
        let name = agent.agent.to_string();
        text += &one(look, &name, &agent.used, agent.context.as_ref());
    }
    if used.gone.turns > 0 {
        text += &one(look, "Agents that left", &used.gone, None);
    }
    for (title, rows) in [("Projects", &used.projects), ("Tasks", &used.tasks)] {
        if !rows.is_empty() {
            text += &look.heading(title);
        }
        for (key, spending) in rows {
            text += &one(look, key, spending, None);
        }
    }
    if !used.missing.is_empty() {
        let names: Vec<_> = used.missing.iter().map(|name| name.as_str()).collect();
        let words = format!("The numbers of {} are missing.", names.join(", "));
        text += &indent(&words, 0, look.width);
    }
    let money = match used.room.cost {
        Some(_) => MONEY_NOTE.to_owned(),
        None => used.room.cost_words(),
    };
    text + &look.hint(&format!("{USED_SOURCE} {money}"))
}
