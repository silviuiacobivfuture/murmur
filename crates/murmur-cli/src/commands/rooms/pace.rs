//! `murmur room pace`: when agents write and when they test. The Human decides it, so an
//! agent that runs this command can only look.

use murmur_proto::{PaceSet, Paces, ProjectPace, Reply, Request, TaskAsk};

use crate::{
    CliError, Env,
    commands::{NO_ROOM, Outcome, changes::by_hand, finish, tasks},
    daemon::Daemon,
    error::exit,
    look::Look,
    text::{clean, indent},
};

pub async fn run(env: &mut Env, typed: Option<String>, set: PaceSet) -> Outcome {
    let is_change = !set.is_empty();
    if is_change {
        by_hand(env)?;
    }
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    if status.room.is_none() {
        return finish(env, &Reply::Done, NO_ROOM);
    }
    let project = typed.map(|typed| tasks::project(&status, &typed));
    let ask = TaskAsk::Pace {
        project: project.transpose()?.map(|one| one.key.clone()),
        set: is_change.then_some(set),
    };
    let Reply::Paces(paces) = daemon.request(env, &Request::Task(ask)).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&paces)?;
        return Ok(exit::OK);
    }
    let text = shown(&env.look(), &paces, is_change);
    env.print(&text)?;
    Ok(exit::OK)
}

fn shown(look: &Look, paces: &Paces, is_change: bool) -> String {
    if paces.projects.is_empty() {
        return "murmur checks no project here, so agents write and test as they like. \
                `murmur room level <project> normal` turns the checks on."
            .into();
    }
    let all: Vec<_> = paces.projects.iter().map(|one| full(look, one)).collect();
    let mut text = all.join("\n") + "\n";
    if let Some(load) = paces.load {
        let words = format!(
            "The processor of this machine was {} percent busy in the last minute, with \
             everything that runs here.",
            load / 10
        );
        text += &indent(&words, 0, look.width);
    }
    text + &look.hint(match is_change {
        true => "This counts on all your machines. Your agents hear it.",
        false => "`murmur room pace <project> test` changes the phase.",
    })
}

fn full(look: &Look, pace: &ProjectPace) -> String {
    let title = match pace.rule.on {
        true => format!("{}  {}", clean(&pace.project), pace.phase.word()),
        false => clean(&pace.project),
    };
    let mut text = look.heading(&title);
    if pace.rule.on {
        text += &indent(pace.phase.about(), 2, look.width);
        text += &indent(&pace.now(), 2, look.width);
    }
    if !pace.written.is_empty() {
        let keys: Vec<_> = pace.written.iter().map(|key| clean(key)).collect();
        let words = format!("Written, not tested: {}", keys.join(", "));
        text += &indent(&words, 2, look.width);
    }
    text + &indent(&pace.rule.words(), 2, look.width)
}
