//! `murmur tasks flow`: the way of work of each project, for a terminal.

use murmur_proto::{
    Check, FLOW_DAYS, FlowAgent, FlowStage, FlowTask, Preset, ProjectFlow, Reply, Request, Stage,
    Stuck, StuckWhy, TaskAsk, TaskFlows, Trend, Turn, Wanted, WorkRole, day_of,
};

use super::{off, project, time::sums, warn};
use crate::{
    CliError, Env,
    commands::Outcome,
    daemon::Daemon,
    error::exit,
    look::{Look, Tone, duration},
    text::{clean, count, indent},
};

/// Tasks of a stage in a terminal. `murmur tasks list` has all.
const SHOWN: usize = 8;

pub async fn run(env: &mut Env, typed: Option<String>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let off = off(&status);
    let mut flows = TaskFlows::default();
    // The reason why there are none is in the reply too, for a script.
    if off.is_none() || env.json {
        let key = match (&typed, off) {
            (Some(typed), None) => Some(project(&status, typed)?.key.clone()),
            _ => None,
        };
        let ask = Request::Task(TaskAsk::Flow { project: key });
        flows = match daemon.request(env, &ask).await? {
            Reply::Flows(flows) => flows,
            _ => return Err(CliError::UnexpectedReply),
        };
    }
    if env.json {
        env.print_json(&flows)?;
        return Ok(exit::OK);
    }
    if let Some(text) = off {
        env.print(text)?;
        return Ok(exit::OK);
    }
    if let Some(problem) = &flows.problem {
        warn(env, problem, flows.at);
    }
    let look = env.look();
    let pictures: Vec<_> = flows
        .projects
        .iter()
        .map(|one| picture(&look, one))
        .collect();
    let text = match pictures.is_empty() {
        true => "There is nothing to show.".into(),
        false => {
            let hint = "All about one: `murmur tasks show <task>`.";
            pictures.join("\n") + "\n" + &look.hint(hint)
        }
    };
    env.print(&text)?;
    Ok(exit::OK)
}

fn picture(look: &Look, flow: &ProjectFlow) -> String {
    let key = clean(&flow.project);
    let name = clean(&flow.name);
    let title = match name == key || name.is_empty() {
        true => key,
        false => format!("{key}  {name}"),
    };
    let mut text = look.heading(&title);
    let way: Vec<_> = flow
        .stages
        .iter()
        .map(|stage| format!("{} {}", stage.stage.word(), stage.count))
        .collect();
    text += &indent(&way.join(" → "), 2, look.width);
    text += &look.paint(
        Tone::Quiet,
        indent(&rules(flow), 2, look.width).trim_end_matches('\n'),
    );
    text.push('\n');
    if !flow.for_you.is_empty() {
        let title = format!("Waits for you ({})", flow.for_you.len());
        text += &format!("\n{}", look.paint(Tone::Warn, &title));
        text.push('\n');
        for one in &flow.for_you {
            let words = format!(
                "{}  {}, for {}",
                clean(&one.key),
                wanted(one.what),
                look.since(one.since)
            );
            text += &indent(&words, 2, look.width);
        }
    }
    if !flow.stuck.is_empty() {
        let title = format!("Does not go on ({})", flow.stuck.len());
        text += &format!("\n{}", look.heading(&title));
        for one in &flow.stuck {
            let words = format!(
                "{}  {}, for {}",
                clean(&one.key),
                stuck(one),
                look.since(one.since)
            );
            text += &indent(&words, 2, look.width);
        }
    }
    let open = flow.stages.iter();
    let open = open.filter(|one| !matches!(one.stage, Stage::Later | Stage::Done));
    for one in open.filter(|one| one.count > 0) {
        text += &format!("\n{}", stage(look, one));
    }
    if flow.stages.iter().all(|one| one.count == 0) {
        text += "\n  No tasks yet. Write one with `murmur tasks new`.\n";
    }
    text += &format!("\n{}", look.heading("Agents"));
    if flow.rules.preset != Preset::Off
        && !flow
            .people
            .iter()
            .any(|one| one.roles.contains(&WorkRole::Worker))
    {
        text += &indent(
            "No agent works on tasks here. `murmur room role <agent@machine> worker` chooses one.",
            2,
            look.width,
        );
    }
    for one in &flow.people {
        text += &indent(&agent(one), 2, look.width);
    }
    if let Some(trend) = &flow.trend {
        text += &format!("\n{}", trends(look, trend));
    }
    if let Some(time) = &flow.time {
        text += &format!("\n{}", sums(look, time));
    }
    text
}

fn rules(flow: &ProjectFlow) -> String {
    let rules = &flow.rules;
    if rules.preset == Preset::Off {
        return "Checks: Off. Agents work freely, and murmur shows the tasks as Plane has them."
            .into();
    }
    let finisher = match rules.has(Check::YouFinish) {
        true => "You finish the tasks",
        false => "The reviewer finishes the tasks",
    };
    format!("Checks: {}. {finisher}.", rules.preset.word())
}

fn wanted(what: Wanted) -> &'static str {
    match what {
        Wanted::Finish => "Ready for you to finish",
        Wanted::Allow => "Written or changed by somebody else",
        Wanted::Refused => "Plane refused your change",
        Wanted::Answer => "Its agent asked you something",
        Wanted::Message => "Its message needs your yes",
    }
}

fn stuck(one: &Stuck) -> String {
    match &one.why {
        StuckWhy::Away => "Agent away".into(),
        StuckWhy::LeadAway => "Waits for the lead, which is away".into(),
        StuckWhy::Error { kind } => format!("Stopped by an error: {}", clean(kind)),
        StuckWhy::Interrupted => "Interrupted".into(),
        StuckWhy::Silent => "No news from its agent".into(),
        StuckWhy::Refused => "Plane refused a change of an agent".into(),
        StuckWhy::Outside { what } => format!("Waits: {}", clean(what)),
        StuckWhy::Rounds { times } => {
            format!("Given back {}", count((*times).into(), "time", "times"))
        }
        StuckWhy::Longer => "Longer than usual".into(),
        StuckWhy::Late { due } => format!("Late: it was due on {}", day_of(*due)),
    }
}

fn stage(look: &Look, stage: &FlowStage) -> String {
    let usual = stage.usual_ms.map_or_else(String::new, |millis| {
        format!(", usually {}", duration(millis / 1000))
    });
    let mut text = look.heading(&format!("{} ({}{usual})", stage.stage.word(), stage.count));
    for task in stage.tasks.iter().take(SHOWN) {
        text += &line(look, task);
    }
    let more = stage.count.saturating_sub(SHOWN.min(stage.tasks.len()));
    if more > 0 {
        text += &format!("  and {more} more\n");
    }
    text
}

fn line(look: &Look, task: &FlowTask) -> String {
    let title = format!("{}  {}", clean(&task.info.key), clean(&task.info.title));
    let mut about = Vec::new();
    about.extend(task.turn.as_ref().map(turn));
    about.push(format!("here for {}", look.since(task.entered)));
    if task.rounds > 0 {
        about.push(format!(
            "given back {}",
            count(task.rounds.into(), "time", "times")
        ));
    }
    let about = indent(&about.join(", "), 4, look.width);
    let about = look.paint(Tone::Quiet, about.trim_end_matches('\n'));
    format!("{}{about}\n", indent(&title, 2, look.width))
}

fn turn(turn: &Turn) -> String {
    match turn {
        Turn::You => "Your turn".into(),
        Turn::Lead => "Turn of the lead".into(),
        Turn::Agent { agent } => format!("Turn of {agent}"),
        Turn::Plane => "Goes to Plane first".into(),
        Turn::Outside => "Waits for something else".into(),
    }
}

fn agent(one: &FlowAgent) -> String {
    let roles = match one.roles.is_empty() {
        true => "no role".into(),
        false => {
            let roles = one.roles.iter().map(|role| match role {
                WorkRole::Worker => "worker",
                WorkRole::Reviewer => "reviewer",
            });
            roles.collect::<Vec<_>>().join(" and ")
        }
    };
    let keys = |keys: &[String]| {
        keys.iter()
            .map(|key| clean(key))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut now = Vec::new();
    if one.away {
        now.push("away".into());
    }
    if !one.doing.is_empty() {
        now.push(format!("works on {}", keys(&one.doing)));
    }
    if !one.reviewing.is_empty() {
        now.push(format!("reviews {}", keys(&one.reviewing)));
    }
    if now.is_empty() {
        now.push("free".into());
    }
    format!("{}  {roles}, {}", one.agent, now.join(", "))
}

fn trends(look: &Look, trend: &Trend) -> String {
    let time = |millis: u64| duration(millis / 1000);
    let done: usize = trend.done.iter().sum();
    let mut lines = vec![count(done, "task done", "tasks done")];
    lines.extend(
        trend
            .median_ms
            .map(|millis| format!("From the first work to done, usually {}", time(millis))),
    );
    lines.extend(
        trend
            .you_ms
            .map(|millis| format!("Waited for you, usually {}", time(millis))),
    );
    lines.extend(
        trend
            .first_try_percent
            .map(|percent| format!("{percent}% accepted without a return")),
    );
    if trend.came_back > 0 {
        let back = count(trend.came_back, "task", "tasks");
        lines.push(format!("{back} opened again after Done"));
    }
    let mut text = look.heading(&format!("Last {FLOW_DAYS} days"));
    for line in lines {
        text += &indent(&line, 2, look.width);
    }
    text
}
