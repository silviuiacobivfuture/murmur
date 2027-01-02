//! `murmur room level` and `murmur room check`: how strictly murmur checks the work in
//! each project. To check less needs the PIN, and to check more needs nothing.

use murmur_proto::{
    Check, Level, Preset, ProjectInfo, ProjectLevel, ProjectLevels, Reply, Request, Status, TaskAsk,
};

use crate::{
    CliError, Env,
    args::{CheckWord, GateWord, LevelWord},
    commands::{NO_ROOM, Outcome, finish, tasks},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    text::{clean, indent},
};

pub async fn level(env: &mut Env, typed: Option<String>, to: Option<LevelWord>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        return finish(env, &Reply::Done, NO_ROOM);
    }
    let project = typed.map(|typed| tasks::project(&status, &typed));
    let project = project.transpose()?;
    let set = to.map(|to| Level::of(to.preset()));
    ask(env, &mut daemon, project, (set, None), &status).await
}

pub async fn check(env: &mut Env, typed: &str, check: CheckWord, switch: GateWord) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        return finish(env, &Reply::Done, NO_ROOM);
    }
    let project = tasks::project(&status, typed)?;
    if switch == GateWord::Once {
        return tasks::gate::project(env, &mut daemon, &project.key, check.check()).await;
    }
    let set = project.level.with(check.check(), switch == GateWord::On);
    ask(env, &mut daemon, Some(project), (Some(set), None), &status).await
}

pub async fn program(
    env: &mut Env,
    typed: &str,
    command: Option<String>,
    is_none: bool,
) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        return finish(env, &Reply::Done, NO_ROOM);
    }
    let project = tasks::project(&status, typed)?;
    let set = (None, command.or_else(|| is_none.then(String::new)));
    ask(env, &mut daemon, Some(project), set, &status).await
}

async fn ask(
    env: &mut Env,
    daemon: &mut Daemon,
    project: Option<&ProjectInfo>,
    (set, program): (Option<Level>, Option<String>),
    status: &Status,
) -> Outcome {
    let is_change = set.is_some() || program.is_some();
    let ask = TaskAsk::Levels {
        project: project.map(|one| one.key.clone()),
        set,
        program,
    };
    let Reply::Levels(levels) = daemon.request(env, &Request::Task(ask)).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&levels)?;
        return Ok(exit::OK);
    }
    let look = env.look();
    env.print(&shown(&look, &levels, status, is_change))?;
    Ok(exit::OK)
}

fn shown(look: &Look, levels: &ProjectLevels, status: &Status, is_change: bool) -> String {
    if levels.projects.is_empty() {
        return "No agent has a project yet. Choose one with `murmur room project \
                <agent@machine>`."
            .into();
    }
    let all: Vec<_> = levels.projects.iter().map(|one| full(look, one)).collect();
    let hint = match is_change {
        true => "This counts on all your machines.",
        false => {
            "`murmur room level <project> normal` changes it. `murmur room check` turns one \
                  check on or off."
        }
    };
    let mut text = all.join("\n") + "\n";
    if !status.settings.tasks {
        text += &indent(
            "Tasks are off in this room, so nothing of this counts now.",
            0,
            look.width,
        );
    }
    text + &look.hint(hint)
}

fn full(look: &Look, one: &ProjectLevel) -> String {
    let rules = &one.rules;
    let mut text = look.heading(&format!("{}  {}", clean(&one.project), rules.preset.word()));
    text += &indent(rules.preset.about(), 2, look.width);
    if rules.is_off() {
        return text;
    }
    text += &indent(&rules.way_words(), 2, look.width);
    for check in Check::ALL {
        let is_on = rules.has(check);
        let word = if is_on { "on " } else { "off" };
        let line = format!("  {word}  {}", check.word());
        text += &match is_on {
            true => line,
            false => look.paint(Tone::Quiet, &line),
        };
        text.push('\n');
    }
    if rules.has(Check::Program) {
        text += &indent(
            &match &one.program {
                Some(command) => {
                    format!("Before they finish a task, agents run: {}", clean(command))
                }
                None => format!(
                    "There is no command for the check \"{}\" yet. Set it with `murmur room \
                     program`.",
                    Check::Program.word()
                ),
            },
            2,
            look.width,
        );
    }
    text
}

/// For one line about a project.
pub fn word(level: &Level) -> &'static str {
    match level.preset {
        Preset::Off => "no checks",
        Preset::Light => "light checks",
        Preset::Normal => "normal checks",
        Preset::Strict => "strict checks",
        Preset::Own => "checks of your choice",
    }
}
