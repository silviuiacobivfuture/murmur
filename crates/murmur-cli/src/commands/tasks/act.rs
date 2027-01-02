//! What the Human does with a task. All of it is by hand: an agent that runs this
//! command must not finish its own work or allow what a stranger wrote.

use murmur_core::Address;
use murmur_proto::{
    Failure, MAX_TASK_NOTE, NamedAct, Planned, Reply, Request, Sender, Status, TaskAct, TaskAsk,
    TaskInfo, TaskPlan, TaskState, TaskWish, WorkRole,
};

use super::{gate, key, place, read, show, write};
use crate::{
    CliError, Env,
    args::{Place, Tasks},
    commands::{
        Outcome,
        changes::{by_hand, code},
        finish,
        rooms::agents_in,
    },
    daemon::Daemon,
    prompt::Offer,
    text::clean,
};

/// Only named in errors of commands without a terminal, which cannot get here.
pub const TERMINAL: &str = "a terminal";

pub async fn run(env: &mut Env, command: Tasks) -> Outcome {
    by_hand(env)?;
    let mut daemon = Daemon::connect(env).await?;
    let daemon = &mut daemon;
    let status = daemon.status().await?;
    let find = |typed: &str| key(&status, typed);
    let done = match command {
        // Handled before, since they decide nothing.
        Tasks::Proposals { .. } | Tasks::Answer { .. } => Err(CliError::UnexpectedReply),
        Tasks::List(_) | Tasks::Show { .. } | Tasks::Flow { .. } | Tasks::Refresh => {
            Err(CliError::UnexpectedReply)
        }
        Tasks::New {
            title,
            draft,
            project,
            later,
            goal,
            plan,
        } => {
            let plan = place::plan(&status, plan, goal);
            let act = write::new(env, &status, title, draft, project, later)?;
            let next = match goal {
                true => "The lead makes tasks for it.",
                false => "The lead gives it to an agent.",
            };
            let done = |key: &str| format!("Created {key}. {next}");
            if plan == TaskPlan::default() {
                send(env, daemon, act, done).await
            } else {
                let ask = |sure| TaskAsk::Plan {
                    from: Sender::User,
                    task: Planned::New(act.clone()),
                    plan: plan.clone(),
                    sure,
                };
                send_as(env, daemon, ask, done).await
            }
        }
        Tasks::Plan { task, plan } => {
            let plan = place::plan(&status, plan, false);
            place::change(env, daemon, find(&task), plan).await
        }
        Tasks::Check { task, check, set } => {
            gate::task(env, daemon, find(&task), (check.check(), set.set())).await
        }
        Tasks::Edit { task, title, draft } => {
            let task = read(env, daemon, &find(&task)).await?.info;
            let draft = write::draft(env, title, draft, &task.title)?;
            let act = TaskAct::Edit {
                task: task.key,
                draft,
            };
            send(env, daemon, act, |key| format!("Wrote {key} again.")).await
        }
        Tasks::Allow { task } => allow(env, daemon, find(&task)).await,
        Tasks::Finish { task } => finish_it(env, daemon, find(&task)).await,
        Tasks::GiveBack { task, missing } => give_back(env, daemon, find(&task), missing).await,
        Tasks::PutAway { task } => put_away(env, daemon, find(&task)).await,
        Tasks::Cancel { task, why } => cancel(env, daemon, find(&task), why).await,
        Tasks::Give { task, agent, note } => {
            let task = read(env, daemon, &find(&task)).await?.info;
            let is_asked = agent.is_none();
            let to = agent_for(env, &status, &task, agent, WorkRole::Worker)?;
            let note = match note {
                Some(note) => note,
                None if is_asked => {
                    env.ask_line("Anything to add? Enter for nothing: ", "a text", TERMINAL)?
                }
                None => String::new(),
            };
            let done = format!("Gave {} to {to}.", clean(&task.key));
            let act = TaskAct::Give {
                task: task.key,
                to,
                note,
            };
            send(env, daemon, act, |_| done.clone()).await
        }
        Tasks::Reviewer { task, agent } => {
            let task = read(env, daemon, &find(&task)).await?.info;
            let by = agent_for(env, &status, &task, agent, WorkRole::Reviewer)?;
            let done = format!("{by} reviews {} now.", clean(&task.key));
            let act = TaskAct::Review { task: task.key, by };
            send(env, daemon, act, |_| done.clone()).await
        }
        Tasks::ToReview {
            task,
            result,
            checked,
        } => {
            let result = words(env, result, "What is possible now?")?;
            let checked = words(env, checked, "How was that checked?")?;
            let act = TaskAct::Finish {
                task: find(&task),
                result,
                checked,
            };
            send(env, daemon, act, |key| format!("Sent {key} to review.")).await
        }
        Tasks::Move { task, to, why } => {
            let (to, word) = match to {
                Place::ToDo => (TaskState::ToDo, "To do"),
                Place::Later => (TaskState::Later, "Later"),
            };
            let why = words(env, why, "Why?")?;
            let task = find(&task);
            let act = TaskAct::Move { task, to, why };
            send(env, daemon, act, |key| format!("Moved {key} to {word}.")).await
        }
        Tasks::Comment { task, text } => {
            let text = words(env, text, "What should everybody know?")?;
            let task = find(&task);
            let act = TaskAct::Comment { task, text };
            send(env, daemon, act, |key| format!("Wrote that about {key}.")).await
        }
        Tasks::Wait { task, what } => {
            let what = words(env, what, "What has to happen first?")?;
            let task = find(&task);
            let act = TaskAct::Wait { task, what };
            send(env, daemon, act, |key| {
                format!("Noted for {key}. Everybody sees why it does not go on.")
            })
            .await
        }
        Tasks::TakeBack { task, why } => {
            let why = words(env, why, "Why?")?;
            let task = find(&task);
            let act = TaskAct::Stop { task, why };
            send(env, daemon, act, |key| {
                format!("Took back {key}. It is in To do, and its agent stops.")
            })
            .await
        }
        Tasks::Unclear { task, what } => {
            let what = words(env, what, "What is not clear?")?;
            let task = find(&task);
            let act = TaskAct::Unclear { task, what };
            send(env, daemon, act, |key| {
                format!("Told the lead about {key}. It writes the task again in simpler words.")
            })
            .await
        }
    }?;
    finish(env, &Reply::Done, &done)
}

/// Does it, and once more if the Human wants it in spite of what the form says.
async fn send(
    env: &mut Env,
    daemon: &mut Daemon,
    act: NamedAct,
    done: impl Fn(&str) -> String,
) -> Result<String, CliError> {
    let ask = |sure| TaskAsk::Act {
        from: Sender::User,
        act: act.clone(),
        sure,
    };
    send_as(env, daemon, ask, done).await
}

/// What was done, with a word about Plane if that does not know yet.
pub fn sent(task: &TaskInfo, done: impl Fn(&str) -> String) -> String {
    let key = clean(&task.key);
    let mut text = done(&key);
    // Plane can still refuse it. Then it is in `murmur requests`.
    if !task.sent {
        text += &format!(" Plane has not taken it yet: `murmur tasks show {key}` says how it is.");
    }
    text
}

async fn send_as(
    env: &mut Env,
    daemon: &mut Daemon,
    ask: impl Fn(bool) -> TaskAsk,
    done: impl Fn(&str) -> String,
) -> Result<String, CliError> {
    let mut sure = false;
    loop {
        match daemon.request(env, &Request::Task(ask(sure))).await {
            Ok(Reply::Task(task)) => return Ok(sent(&task.info, done)),
            // Nothing is left of what Plane never took and was put away.
            Ok(Reply::Done) => return Ok(done("it")),
            Ok(_) => return Err(CliError::UnexpectedReply),
            Err(error) if !sure && matches!(code(&error), "task.form" | "task.alike") => {
                env.warn(&error.failure());
                if !env.agree("Do it anyway?", false, TERMINAL)? {
                    return Err(CliError::Declined);
                }
                sure = true;
            }
            Err(error) => return Err(error),
        }
    }
}

/// Shows a task, so that nobody decides about one that they did not see.
async fn look_at(env: &mut Env, daemon: &mut Daemon, key: &str) -> Result<TaskInfo, CliError> {
    let task = read(env, daemon, key).await?;
    let text = show::full(&env.err_look(), &task);
    env.note(&text);
    Ok(task.info)
}

async fn allow(env: &mut Env, daemon: &mut Daemon, key: String) -> Result<String, CliError> {
    let task = look_at(env, daemon, &key).await?;
    env.note("Your agents do what it says.");
    let question = show::question(&task, TaskWish::Allow);
    env.confirm_with(&question, false)?;
    // The daemon refuses it if that is not what it says any more.
    let act = TaskAct::Allow {
        task: task.key,
        text: Some(task.seen),
    };
    send(env, daemon, act, |key| {
        format!("Allowed {key}. Your agents may begin.")
    })
    .await
}

async fn finish_it(env: &mut Env, daemon: &mut Daemon, key: String) -> Result<String, CliError> {
    let task = look_at(env, daemon, &key).await?;
    let question = show::question(&task, TaskWish::Finish);
    env.confirm_with(&question, false)?;
    let act = TaskAct::Accept { task: task.key };
    send(env, daemon, act, |key| format!("Finished {key}.")).await
}

async fn give_back(
    env: &mut Env,
    daemon: &mut Daemon,
    task: String,
    missing: Option<String>,
) -> Result<String, CliError> {
    if missing.is_none() {
        look_at(env, daemon, &task).await?;
    }
    let missing = words(env, missing, "What is missing?")?;
    let act = TaskAct::GiveBack { task, missing };
    send(env, daemon, act, |key| {
        format!("Gave back {key}. Its agent reads this and goes on with it.")
    })
    .await
}

async fn cancel(
    env: &mut Env,
    daemon: &mut Daemon,
    key: String,
    why: Option<String>,
) -> Result<String, CliError> {
    let task = look_at(env, daemon, &key).await?;
    let why = words(env, why, "Why?")?;
    env.confirm_with("Cancel this task? You can open it again.", false)?;
    let act = TaskAct::Cancel {
        task: task.key,
        why,
    };
    send(env, daemon, act, |key| {
        format!("Cancelled {key}. `murmur tasks move {key} to-do` opens it again.")
    })
    .await
}

async fn put_away(env: &mut Env, daemon: &mut Daemon, task: String) -> Result<String, CliError> {
    let act = TaskAct::PutAway {
        task,
        acts: Vec::new(),
    };
    send(env, daemon, act, |key| {
        format!("Put away what Plane refused of {key}. The task stays as it is.")
    })
    .await
}

/// The Human's answer to what they are asked about a task.
pub async fn answer(
    env: &mut Env,
    daemon: &mut Daemon,
    (task, wish): (&TaskInfo, TaskWish),
    allow: bool,
    words: Option<String>,
) -> Result<String, CliError> {
    by_hand(env)?;
    let key = task.key.clone();
    match (wish, allow) {
        (TaskWish::Allow, true) => self::allow(env, daemon, key).await,
        (TaskWish::Allow, false) => cancel(env, daemon, key, words).await,
        (TaskWish::Finish, true) => finish_it(env, daemon, key).await,
        (TaskWish::Finish, false) => give_back(env, daemon, key, words).await,
        // It did not happen, whatever the Human says now.
        (TaskWish::Refused, _) => put_away(env, daemon, key).await,
    }
}

/// A text that has to be there, asked for if it was not given.
pub fn words(env: &mut Env, given: Option<String>, question: &str) -> Result<String, CliError> {
    let check = |text: &str| {
        let count = text.chars().count();
        let (message, fix) = match () {
            () if text.trim().is_empty() => {
                ("there is no text yet".into(), "write at least a few words")
            }
            () if count > MAX_TASK_NOTE => (
                format!("the text has {count} characters, not {MAX_TASK_NOTE} at most"),
                "write it shorter",
            ),
            () => return Ok(()),
        };
        Err(Failure {
            code: "cli.usage".into(),
            message,
            why: "whoever goes on with the task reads it".into(),
            fix: fix.into(),
        })
    };
    if let Some(given) = given {
        return match check(&given) {
            Ok(()) => Ok(given),
            Err(Failure { message, fix, .. }) => Err(CliError::Usage { message, fix }),
        };
    }
    env.ask_checked((question, ""), &check, "a text", TERMINAL)
}

/// The agent that is named, or one of those with the role. Whoever worked on a task
/// never reviews it.
fn agent_for(
    env: &mut Env,
    status: &Status,
    task: &TaskInfo,
    named: Option<String>,
    role: WorkRole,
) -> Result<Address, CliError> {
    if let Some(named) = named {
        return Ok(named.parse()?);
    }
    let fits = |agent: &Address| role == WorkRole::Worker || task.worker.as_ref() != Some(agent);
    let agents: Vec<_> = agents_in(status, &task.project)
        .filter(|one| one.roles.contains(&role) && fits(&one.agent))
        .map(|one| one.agent.clone())
        .collect();
    let question = match role {
        WorkRole::Worker => "Who gets it?",
        WorkRole::Reviewer => "Who reviews it?",
    };
    if agents.is_empty() {
        return Err(CliError::Usage {
            message: format!("no agent in {} has the role for this", clean(&task.project)),
            fix: format!(
                "give one the role first: `murmur room role <agent@machine> {}`",
                role.word()
            ),
        });
    }
    let names: Vec<_> = agents.iter().map(ToString::to_string).collect();
    let offers: Vec<_> = names.iter().map(|name| Offer::new(name, "")).collect();
    let place = env.choose(question, &offers, TERMINAL)?;
    Ok(agents[place].clone())
}
