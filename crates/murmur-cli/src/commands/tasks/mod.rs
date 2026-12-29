//! `murmur tasks`: what is to do, kept in Plane, and the Human's part in it.

mod act;
mod possible;
mod show;
mod write;

use murmur_core::{Label, Named, check_name};
use murmur_proto::{Reply, Request, Status, Task, TaskAsk, TaskInfo, TaskList, TeamInfo};

pub use act::answer;
pub use show::{card, question, wish};

use super::{NO_ROOM, Outcome, finish};
use crate::{
    CliError, Env,
    args::{StateWord, TaskFilter, Tasks},
    daemon::Daemon,
    error::exit,
    text::count,
};

pub async fn run(env: &mut Env, command: Option<Tasks>) -> Outcome {
    let command = command.unwrap_or(Tasks::List(TaskFilter::default()));
    match command {
        Tasks::List(filter) => list(env, filter).await,
        Tasks::Show { task } => {
            let mut daemon = Daemon::connect(env).await?;
            let status = daemon.status().await?;
            let task = read(env, &mut daemon, &key(&status, &task)).await?;
            if env.json {
                env.print_json(&serde_json::json!({ "task": task }))?;
                return Ok(exit::OK);
            }
            let look = env.look();
            let hint = possible::possible(&task.info);
            let text = show::full(&look, &task) + "\n" + &look.hint(&hint);
            env.print(&text)?;
            Ok(exit::OK)
        }
        Tasks::Refresh => {
            let mut daemon = Daemon::connect(env).await?;
            let ask = Request::Task(TaskAsk::Refresh);
            let reply = daemon.perform(env, &ask).await?;
            finish(env, &reply, "murmur looks in Plane now.")
        }
        command => act::run(env, command).await,
    }
}

/// As the daemon writes it, whether typed in small or capital letters.
pub fn key(status: &Status, typed: &str) -> String {
    let typed = typed.trim();
    let mut tasks = status.tasks.iter();
    let known = tasks.find(|task| task.key.eq_ignore_ascii_case(typed));
    match known {
        Some(task) => task.key.clone(),
        None if typed.contains('-') => typed.to_uppercase(),
        None => typed.into(),
    }
}

pub async fn read(env: &mut Env, daemon: &mut Daemon, key: &str) -> Result<Task, CliError> {
    let ask = Request::Task(TaskAsk::Show { task: key.into() });
    match daemon.request(env, &ask).await? {
        Reply::Task(task) => Ok(task),
        _ => Err(CliError::UnexpectedReply),
    }
}

/// The teams that work with tasks.
pub fn teams(status: &Status) -> Vec<&TeamInfo> {
    let teams = status.teams.iter();
    let has_tasks = |team: &&TeamInfo| team.settings.as_ref().is_some_and(|now| now.tasks);
    teams.filter(has_tasks).collect()
}

const OFF: &str = "Tasks are off. With tasks, you write what you want, and your agents share the \
                   work. The list is kept in Plane, a program for projects that you or your \
                   company runs. Connect it with `murmur plane connect`.";
const NO_TEAM: &str = "No team works with tasks yet. Turn them on with `murmur teams tasks <team> \
                       on`, and choose a project with `murmur teams project <team> add <key>`.";
const NONE: &str = "No open tasks. Write what you want to have with `murmur tasks new`. The lead \
                    gives it to an agent.";

/// Why there can be none, if that is so.
fn off(status: &Status) -> Option<&'static str> {
    if status.room.is_none() {
        Some(NO_ROOM)
    } else if status.plane.is_none() {
        Some(OFF)
    } else if teams(status).is_empty() {
        Some(NO_TEAM)
    } else {
        None
    }
}

async fn list(env: &mut Env, filter: TaskFilter) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let team: Option<Label> = match &filter.team {
        Some(team) => Some(super::teams::find(&status, team)?.name.clone()),
        None => None,
    };
    let off = off(&status);
    let mut list = TaskList::default();
    if off.is_none() {
        let state = filter.state.and_then(StateWord::state);
        let closed = filter.all || state.is_some_and(|state| !state.is_open());
        let ask = Request::Task(TaskAsk::List { team, closed });
        list = match daemon.request(env, &ask).await? {
            Reply::Tasks(list) => list,
            _ => return Err(CliError::UnexpectedReply),
        };
        list.tasks.retain(|task| match (filter.state, state) {
            (Some(_), Some(state)) => task.state == state,
            (Some(_), None) => show::group(task).0 == 0,
            (None, _) => true,
        });
    }
    // The daemon has them by state, with the longest waiting first in each.
    list.tasks.sort_by_key(|task| show::group(task).0);
    if env.json {
        env.print_json(&list)?;
        return Ok(exit::OK);
    }
    if let Some(problem) = &list.problem {
        if problem.code.starts_with("plane.") {
            env.note("Plane does not answer. This list may be old.");
        }
        env.warn(problem);
    }
    let look = env.look();
    let is_filtered = filter.team.is_some() || filter.state.is_some();
    let text = match off {
        Some(text) => text.into(),
        None if list.tasks.is_empty() && is_filtered => {
            "No such tasks. `murmur tasks` shows all that are open.".into()
        }
        // What is wrong was said above.
        None if list.tasks.is_empty() && list.problem.is_some() => "No tasks to show.".into(),
        None if list.tasks.is_empty() => NONE.into(),
        None => {
            let mut text = show::list(&look, &list.tasks) + "\n";
            if list.more {
                text += "There are more than fit here. Choose a team with --team.\n";
            }
            text + &look.hint("All about one: `murmur tasks show <task>`.")
        }
    };
    env.print(&text)?;
    Ok(exit::OK)
}

/// For `status`: how many are open, if tasks are in use.
pub fn summary(tasks: &[TaskInfo]) -> String {
    let yours = tasks.iter().filter(|task| show::group(task).0 == 0).count();
    let open = count(tasks.len(), "open task", "open tasks");
    match yours {
        0 => open,
        1 => format!("{open}, 1 of them needs you"),
        yours => format!("{open}, {yours} of them need you"),
    }
}

/// The team that is named, or the only one that has tasks.
fn named_team(typed: &str) -> Result<Label, CliError> {
    Ok(check_name(Named::Team, typed)?)
}
