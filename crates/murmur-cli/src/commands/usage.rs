//! `murmur agents usage`, `status`, `compact` and `clear`: what the / commands of these
//! names are in Claude Code.

use murmur_core::Address;
use murmur_proto::{
    AgentSpent, AgentState, ClaudeScreen, ContextUse, DriveAsk, DriveReply, Fill, FreshAsk,
    MONEY_NOTE, NoPlan, OLD_PLAN_NOTE, PLAN_NOTE, PLAN_WINDOWS, PlanUse, Reply, Spending, Status,
    WindowNow,
};

use super::{Outcome, drive, finish};
use crate::{
    CliError, Env,
    args::{Clear, Compact},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::{clean, clean_lines, indent},
};

const BAR: u32 = 20;

pub fn tone(percent: u32) -> Tone {
    match Fill::of(percent) {
        Fill::Free => Tone::Good,
        Fill::Nearly => Tone::Warn,
        Fill::Full => Tone::Bad,
    }
}

/// Such as "82%, nearly full".
pub fn short(percent: u32) -> String {
    match Fill::of(percent).word() {
        Some(word) => format!("{percent}%, {word}"),
        None => format!("{percent}%"),
    }
}

fn bar(look: &Look, percent: u32) -> String {
    let full = (percent.min(100) * BAR).div_ceil(100);
    let text = |sign: &str, count: u32| (0..count).map(|_| sign).collect::<String>();
    look.paint(tone(percent), &text("█", full)) + &look.paint(Tone::Quiet, &text("░", BAR - full))
}

pub async fn compact(env: &mut Env, daemon: &mut Daemon, args: Compact) -> Outcome {
    drive::by_hand(env)?;
    let agent: Address = args.agent.parse()?;
    let words = args.words.join(" ");
    drive::start(env, daemon, &agent, ("compact", &words, args.no_wait)).await
}

pub async fn clear(env: &mut Env, daemon: &mut Daemon, args: Clear) -> Outcome {
    drive::by_hand(env)?;
    let agent: Address = args.agent.parse()?;
    let state = drive::look(env, daemon, &agent).await?;
    let fresh = |sure| DriveAsk::Fresh {
        agent: agent.clone(),
        fresh: FreshAsk {
            conversation: state.conversation.clone(),
            words: args.words.join(" "),
            sure,
        },
    };
    let mut reply = drive::ask(env, daemon, fresh(args.yes)).await?;
    if let DriveReply::Asks { lines, .. } = &reply {
        env.note(&clean_lines(&lines.join("\n")));
        env.confirm(&format!("Begin a new conversation in {agent}?"), false)?;
        reply = drive::ask(env, daemon, fresh(true)).await?;
    }
    let DriveReply::Began { id } = reply else {
        return Err(CliError::UnexpectedReply);
    };
    if args.no_wait {
        let done = format!("{agent} begins a new conversation when its turn is over.");
        return finish(env, &Reply::Drive(DriveReply::Began { id }), &done);
    }
    if !env.json {
        env.busy(&format!(
            "{agent} begins a new conversation when its turn is over"
        ));
    }
    drive::wait(env, daemon, &agent, &id).await
}

/// One panel. The screen says which part comes first.
pub async fn show(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    (agent, screen): (&Address, ClaudeScreen),
) -> Outcome {
    drive::by_hand(env)?;
    let state = drive::look(env, daemon, agent).await?;
    let plan = status.plan_of(agent);
    if env.json {
        env.print_json(&serde_json::json!({
            "agent": agent,
            "model": state.now,
            "used": state.used,
            "about": state.about,
            "plan": plan.as_ref().ok(),
            "no_plan": plan.as_ref().err(),
        }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let used = usage(&look, state.used.as_deref(), &plan);
    let about = about(&look, &state);
    let text = look.heading(&agent.to_string());
    let text = match screen {
        ClaudeScreen::Status => format!("{text}{about}\n{used}"),
        _ => format!("{text}{used}\n{about}"),
    };
    env.print(&text)?;
    Ok(exit::OK)
}

fn row(name: &str, value: &str) -> String {
    format!("  {name:<14}{value}\n")
}

fn usage(look: &Look, used: Option<&AgentSpent>, plan: &Result<PlanUse, NoPlan>) -> String {
    let context = used.and_then(|used| used.context.clone());
    let mut text = filled(look, &context.unwrap_or_default());
    match plan {
        Ok(plan) => text += &windows(look, plan),
        Err(why) => {
            text += &row("Plan", why.short());
            text += &indent(why.words(), 16, look.width);
        }
    }
    let Some(used) = used else {
        return text;
    };
    for (name, one) in [
        ("Conversation", &used.talk),
        ("Today", &used.today),
        ("In all", &used.all),
    ] {
        text += &spent(look, name, one);
    }
    if used.all.cost.is_some() {
        text += &look.hint(MONEY_NOTE);
    }
    text
}

fn filled(look: &Look, context: &ContextUse) -> String {
    let words = context.words();
    match context.percent() {
        Some(percent) => {
            let word = Fill::of(percent).word();
            let word = word.map_or_else(String::new, |word| format!(", {word}"));
            row("Context", &format!("{}  {words}{word}", bar(look, percent)))
        }
        None => row("Context", &words),
    }
}

fn windows(look: &Look, plan: &PlanUse) -> String {
    let mut text = String::new();
    for (kind, title) in PLAN_WINDOWS {
        let window = plan.window(kind, look.now());
        let words = window.words(|at| look.time(at));
        text += &match window {
            WindowNow::Used { percent, .. } => {
                row(title, &format!("{}  {words}", bar(look, percent)))
            }
            WindowNow::Over | WindowNow::Unknown => row(title, &words),
        };
    }
    let age = match plan.is_old(look.now()) {
        true => format!(" {OLD_PLAN_NOTE}"),
        false => String::new(),
    };
    let said = format!(
        "Claude said so {} ago.{age} {PLAN_NOTE}",
        look.since(plan.at)
    );
    text + &indent(&said, 16, look.width)
}

fn spent(look: &Look, name: &str, one: &Spending) -> String {
    let mut text = row(name, &one.words());
    if !one.subagents.is_none() {
        let words = format!("Subagents: {}.", one.subagents.words());
        text += &indent(&words, 16, look.width);
    }
    if one.cost.is_some() {
        text += &indent(&one.cost_words(), 16, look.width);
    }
    text
}

fn about(look: &Look, state: &AgentState) -> String {
    let mut text = row("Model", &drive::words(&state.now));
    let Some(about) = &state.about else {
        return text + &look.hint("Only the owner of its machine sees more.");
    };
    let or = |value: &str| match clean(value) {
        value if value.trim().is_empty() => "Not known".to_owned(),
        value => value,
    };
    text += &row("Folder", &or(&about.folder));
    text += &row("Claude Code", &or(&about.version));
    text += &row("Account", about.account.words());
    match (about.knows_servers, about.servers.is_empty()) {
        (false, _) => text += &row("MCP servers", "Not known"),
        (true, true) => text += &row("MCP servers", "None"),
        (true, false) => {
            for (at, (name, how)) in about.servers.iter().enumerate() {
                let title = if at == 0 { "MCP servers" } else { "" };
                text += &row(title, &format!("{}: {}", clean(name), how.title()));
            }
        }
    }
    text
}
