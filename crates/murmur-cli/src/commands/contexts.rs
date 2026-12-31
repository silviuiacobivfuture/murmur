//! `murmur context`: the texts that tell agents how to work.

mod help_me;
mod wishes;

use murmur_proto::{
    Author, ContextAsk, ContextInfo, ContextOf, ContextRead, ContextReply, ContextVersion,
    ContextWay, Reply, Request, Sender,
};
pub use wishes::{accept, card, open, refuse, withdraw};

use super::{Outcome, changes, finish};
use crate::{
    CliError, Env,
    args::{Context, ContextText, Switch, Which},
    daemon::Daemon,
    editor::{self, Draft},
    error::exit,
    look::{Look, Tone},
    text::{clean, clean_lines, indent},
};

const WAITS: &str = "Nothing has changed yet. This waits for the Human who decides, on all of \
                     their machines and on their phone. Do not ask again.";

pub async fn run(env: &mut Env, command: Option<Context>) -> Outcome {
    match command {
        None | Some(Context::Show { of: None, .. }) => overview(env).await,
        Some(Context::Show {
            of: Some(of),
            versions,
            as_read,
        }) => match (as_read, of.of()?) {
            (true, ContextOf::Agent(agent)) => {
                let ask = ContextAsk::AsRead {
                    agent,
                    whole: false,
                };
                let ContextReply::Read(read) = ask_once(env, ask).await? else {
                    return Err(CliError::UnexpectedReply);
                };
                print_read(env, read)
            }
            (true, _) => Err(CliError::Usage {
                message: "only an agent reads the texts together".into(),
                fix: "name an agent: `murmur context show AGENT@MACHINE --as-read`".into(),
            }),
            (false, of) => {
                let mut daemon = Daemon::connect(env).await?;
                let info = info(env, &mut daemon, of).await?;
                print_info(env, info, versions)
            }
        },
        Some(Context::Edit { of }) => edit(env, &of).await,
        Some(Context::Set { of, text, writer }) => {
            let (of, from) = (of.of()?, writer.sender()?);
            let text = written(env, text)?;
            let mut daemon = Daemon::connect(env).await?;
            let ask = ContextAsk::Set {
                from,
                over: None,
                text,
                of: of.clone(),
            };
            change(env, &mut daemon, ask, &format!("{} changed.", title(&of))).await
        }
        Some(Context::Back { of, to }) => {
            let of = of.of()?;
            let done = format!("{} is an older version again.", title(&of));
            let ask = ContextAsk::Back { of, version: to };
            let mut daemon = Daemon::connect(env).await?;
            change(env, &mut daemon, ask, &done).await
        }
        Some(Context::HelpMe {
            of,
            wish,
            facts,
            folder,
        }) => help_me::run(env, of.of()?, wish, facts, folder).await,
        Some(Context::Propose {
            of,
            text,
            instead,
            why,
            writer,
        }) => {
            let (of, from) = (of.of()?, writer.sender()?);
            let text = written(env, text)?;
            let ask = ContextAsk::Propose {
                from,
                of,
                way: match instead {
                    true => ContextWay::Replace,
                    false => ContextWay::Add,
                },
                text,
                why: why.unwrap_or_default(),
            };
            let mut daemon = Daemon::connect(env).await?;
            change(env, &mut daemon, ask, "").await
        }
        Some(Context::Share { agent, switch }) => {
            let agent: murmur_core::Address = agent.parse()?;
            let shared = switch == Switch::On;
            let done = match shared {
                true => format!("The other Humans of the room can read the text of {agent} now."),
                false => format!("Only you can read the text of {agent} now."),
            };
            let mut daemon = Daemon::connect(env).await?;
            let ask = ContextAsk::Share { agent, shared };
            change(env, &mut daemon, ask, &done).await
        }
        Some(Context::Subagents { switch }) => {
            let on = switch == Switch::On;
            let done = match on {
                true => "Each new subagent gets the texts too now. That costs tokens each time.",
                false => "Subagents do not get the texts any more.",
            };
            let mut daemon = Daemon::connect(env).await?;
            change(env, &mut daemon, ContextAsk::Subagents { on }, done).await
        }
    }
}

fn written(env: &mut Env, text: ContextText) -> Result<String, CliError> {
    Ok(match (text.text, text.file) {
        (Some(text), _) => text.trim().to_owned(),
        (None, Some(file)) => editor::read(&env.absolute(&file))?,
        (None, None) => env.read_text()?.trim().to_owned(),
    })
}

async fn ask_once(env: &mut Env, ask: ContextAsk) -> Result<ContextReply, CliError> {
    let mut daemon = Daemon::connect(env).await?;
    ask_daemon(env, &mut daemon, ask).await
}

pub(super) async fn ask_daemon(
    env: &mut Env,
    daemon: &mut Daemon,
    ask: ContextAsk,
) -> Result<ContextReply, CliError> {
    match daemon.request(env, &Request::Context(ask)).await? {
        Reply::Context(reply) => Ok(reply),
        _ => Err(CliError::UnexpectedReply),
    }
}

/// Changes something, or leaves a proposal.
pub(super) async fn change(
    env: &mut Env,
    daemon: &mut Daemon,
    ask: ContextAsk,
    done: &str,
) -> Outcome {
    let reply = match daemon.request(env, &Request::Context(ask)).await {
        Err(error) if changes::code(&error) == "context.same" => {
            return finish(env, &Reply::Done, "That is the text already.");
        }
        reply => reply?,
    };
    match &reply {
        Reply::Done => finish(env, &reply, done),
        Reply::Context(ContextReply::Waits { .. }) if env.json => {
            env.print_json(&reply)?;
            Ok(exit::OK)
        }
        Reply::Context(ContextReply::Waits { .. }) => {
            env.print(WAITS)?;
            Ok(exit::OK)
        }
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn info(env: &mut Env, daemon: &mut Daemon, of: ContextOf) -> Result<ContextInfo, CliError> {
    match ask_daemon(env, daemon, ContextAsk::Show { of }).await? {
        ContextReply::Text(info) => Ok(info),
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn edit(env: &mut Env, of: &Which) -> Outcome {
    changes::by_hand(env)?;
    let mut daemon = Daemon::connect(env).await?;
    let info = info(env, &mut daemon, of.of()?).await?;
    if !info.may_write {
        return Err(not_yours(&info.of));
    }
    let draft = Draft::write(env, info.text())?;
    let text = draft.text()?;
    if text == info.text().trim() {
        return finish(env, &Reply::Done, "You changed nothing.");
    }
    match save(env, &mut daemon, &info, text).await {
        Err(error) => Err(draft.lost(env, error)),
        saved => saved,
    }
}

/// Writes over the version that `info` has, and over no other one.
pub(super) async fn save(
    env: &mut Env,
    daemon: &mut Daemon,
    info: &ContextInfo,
    text: String,
) -> Outcome {
    let ask = ContextAsk::Set {
        from: Sender::User,
        of: info.of.clone(),
        text,
        over: Some(info.version().into()),
    };
    let done = format!("{} changed.", title(&info.of));
    change(env, daemon, ask, &done).await
}

pub(super) fn not_yours(of: &ContextOf) -> CliError {
    CliError::Usage {
        message: format!("{} is not yours to write", title(of)),
        fix: "propose a change: `murmur context propose AGENT@MACHINE`".into(),
    }
}

pub(super) fn title(of: &ContextOf) -> String {
    match of {
        ContextOf::Global => "The text for all of your agents".into(),
        ContextOf::Room => "The text of the room".into(),
        ContextOf::Agent(agent) => format!("The text of {agent}"),
    }
}

async fn overview(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        return finish(env, &Reply::Done, super::NO_ROOM);
    }
    let mut all = vec![ContextOf::Global, ContextOf::Room];
    for machine in &status.machines {
        for agent in &machine.agents {
            all.push(ContextOf::Agent(murmur_core::Address {
                agent: agent.name.clone(),
                machine: machine.name.clone(),
            }));
        }
    }
    let mut infos = Vec::new();
    for of in all {
        infos.push(info(env, &mut daemon, of).await?);
    }
    if env.json {
        env.print_json(&serde_json::json!({ "texts": infos }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let mut out = String::new();
    for info in &infos {
        out += &format!("{}\n", look.paint(Tone::Strong, &title(&info.of)));
        let about = match info.versions.first() {
            Some(now) if !now.text.is_empty() => {
                let count = now.text.chars().count();
                format!("{count} characters, {}", who(&look, now))
            }
            _ if !info.may_write => "Not shown to you".into(),
            _ => "Empty".into(),
        };
        out += &indent(&about, 2, look.width);
    }
    let subagents = infos.first().is_some_and(|info| info.subagents);
    out += &look.hint(&format!(
        "An agent gets the first two and its own text. Subagents {}. `murmur context edit \
         global` changes the first one.",
        if subagents {
            "get them too"
        } else {
            "do not get them"
        }
    ));
    env.print(&out)?;
    Ok(exit::OK)
}

fn who(look: &Look, version: &ContextVersion) -> String {
    let place = version
        .machine
        .as_ref()
        .map(|machine| format!(" on {machine}"));
    let by = match &version.by {
        Author::Human => "you".into(),
        Author::Somebody => "somebody without a PIN".into(),
        Author::Agent(agent) => agent.to_string(),
    };
    let from = version
        .from
        .as_ref()
        .map(|from| format!(", proposed by {}", clean(from)));
    let time = look.time(version.at);
    let (place, from) = (place.unwrap_or_default(), from.unwrap_or_default());
    format!("by {by}{place}{from}, {time}")
}

fn print_info(env: &mut Env, info: ContextInfo, versions: bool) -> Outcome {
    if env.json {
        env.print_json(&Reply::Context(ContextReply::Text(info)))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let mut out = format!("{}\n", look.heading(&title(&info.of)));
    let now = info.versions.first();
    out += &match now {
        Some(now) if !now.text.is_empty() => {
            let count = now.text.chars().count();
            let most = info.most;
            let about = format!("{count} of {most} characters, {}", who(&look, now));
            format!("{}\n{}\n", clean_lines(&now.text), look.hint(&about))
        }
        _ if !info.may_write => "Its Human does not show you this text.\n".into(),
        _ => "There is no text.\n".into(),
    };
    if info.shared {
        out += "The other Humans of the room can read it.\n";
    }
    if let Some(lost) = info
        .versions
        .get(1)
        .filter(|_| now.is_some_and(|now| now.unseen))
    {
        out += &format!(
            "Somebody wrote another text at the same time, version {}. `--versions` shows it.\n",
            clean(&lost.id)
        );
    }
    for note in &info.notes {
        out += &format!("{}\n", clean(note));
    }
    if versions {
        for version in &info.versions {
            let id = look.paint(Tone::Strong, &clean(&version.id));
            out += &format!("\n{id} {}\n", who(&look, version));
            out += &indent(&clean_lines(&version.text), 2, look.width);
        }
    }
    env.print(&out)?;
    Ok(exit::OK)
}

fn print_read(env: &mut Env, read: ContextRead) -> Outcome {
    if env.json {
        env.print_json(&Reply::Context(ContextReply::Read(read)))?;
        return Ok(exit::OK);
    }
    for note in &read.notes {
        env.note(&clean(note));
    }
    if read.parts.is_empty() {
        env.print("This agent gets no text.")?;
        return Ok(exit::OK);
    }
    // Word for word, so no line is broken.
    let parts: String = read.parts.iter().map(|part| part.text.as_str()).collect();
    let text = clean_lines(&format!("{}{parts}", read.intro));
    env.write_raw(format!("{}\n", text.trim_end()).as_bytes())?;
    Ok(exit::OK)
}
