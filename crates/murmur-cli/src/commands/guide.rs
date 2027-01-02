//! The last step of setup, and the list of what can be added after it:
//! `murmur_proto::Guide`, which the window and the page show with the same words. At a
//! terminal it leads from step to step, and another command does each of them as well.

mod first;

use std::time::Duration;

use murmur_core::Address;
use murmur_proto::{
    ArrangeAsk, GUIDE, Guide, GuideMark, GuideStep, Request, START, Status, Step, WorkRole,
};
use tokio::time::sleep;

use super::{Outcome, members, pin, policy, rooms, welcome};
use crate::{
    CliError, Env,
    args::{self, Asker, RoleWord, Target, Writer},
    daemon::Daemon,
    error::exit,
    look::{Look, Tone},
    prompt::Offer,
    talk::or_interrupted,
    text::{WHOLE, indent},
};

const FLAG: &str = "a terminal";
const PAUSE: Duration = Duration::from_secs(1);

/// The whole list. The step that is next also says how to do it.
pub fn view(look: &Look, guide: &Guide) -> String {
    let progress = look.paint(Tone::Quiet, &guide.progress());
    let mut text = format!("{}  {progress}\n", look.paint(Tone::Title, GUIDE));
    let mut number = 0;
    for step in guide.steps.iter().filter(|step| !step.is_extra) {
        number += 1;
        text += &heading(look, step, &number.to_string());
        text += &match step.mark {
            GuideMark::Done => sentence(look, Tone::Quiet, &step.state),
            GuideMark::Now => how(look, step),
            _ => String::new(),
        };
    }
    if guide.steps.iter().any(|step| step.is_extra) {
        text += &format!("\n{}", look.heading("If you want"));
    }
    for step in guide.steps.iter().filter(|step| step.is_extra) {
        text += &heading(look, step, "-");
        if step.mark == GuideMark::Optional {
            let command = format!("{} `{}`", step.why, command(step.step));
            text += &sentence(look, Tone::Plain, &command);
        }
    }
    text
}

/// For the overview: what is next, as long as the room does not work.
pub fn next(status: &Status) -> Option<&'static str> {
    status.room.as_ref()?;
    let guide = Guide::of(status).filter(Guide::is_on_home)?;
    guide.now().map(|step| step.title)
}

fn command(step: Step) -> &'static str {
    match step {
        Step::Keys => "murmur hotkeys install",
        Step::Phone => "murmur web phone",
        Step::Pin => "murmur pin set",
        Step::Tasks => "murmur plane connect",
        Step::Colleague => "murmur invite <name>",
        _ => "murmur setup",
    }
}

fn heading(look: &Look, step: &GuideStep, number: &str) -> String {
    if step.mark == GuideMark::Done {
        return format!("{} {}\n", look.paint(Tone::Good, "✓"), step.title);
    }
    let tone = match step.mark {
        GuideMark::Now => Tone::Title,
        _ => Tone::Quiet,
    };
    let word = look.paint(Tone::Quiet, step.word);
    format!("{} {}  {word}\n", look.paint(tone, number), step.title)
}

fn sentence(look: &Look, tone: Tone, text: &str) -> String {
    let lines = indent(text, 2, look.width.map(|width| width.min(80)));
    let lines = lines.lines().map(|line| look.commands(tone, line) + "\n");
    lines.collect()
}

fn how(look: &Look, step: &GuideStep) -> String {
    let mut text = sentence(look, Tone::Plain, step.why);
    text += &sentence(look, Tone::Quiet, &step.state);
    for line in &step.lines {
        text += &sentence(look, Tone::Plain, &line.text);
        if let Some(copy) = &line.copy {
            text += &format!("{WHOLE}    {}\n", look.paint(Tone::Code, copy));
        }
    }
    text
}

/// What the Human wants to do about a step.
#[derive(Clone, Copy)]
enum Choice {
    Do,
    /// The second button of the window and the page.
    Other,
    Look,
    Skip,
    Back,
    Stop,
    Hide,
}

/// Leads through what is left, for a person at a terminal. Everybody else gets the list.
pub async fn lead(env: &mut Env) -> Outcome {
    let result = walk(env).await;
    match result {
        Err(CliError::Interrupted | CliError::Declined) => {
            env.note(
                "\nStopped. Everything until here is kept. To go on, run `murmur setup` again.",
            );
            Ok(exit::OK)
        }
        result => result,
    }
}

async fn walk(env: &mut Env) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    // Setup counted the steps already, so the whole list would only repeat them.
    let mut is_first = !env.has_plan();
    loop {
        let status = daemon.status().await?;
        let Some(guide) = Guide::of(&status) else {
            return Ok(exit::OK);
        };
        let Some(step) = guide.now().cloned() else {
            return rest(env, &mut daemon).await;
        };
        let look = env.err_look();
        if is_first {
            env.note(&format!("\n{}", view(&look, &guide)));
        } else {
            env.note(&format!("\n{}", how(&look, &step)));
        }
        is_first = false;
        if !env.can_ask() {
            return Ok(exit::OK);
        }
        let (offers, choices) = offers(&step, false);
        let choice = choices[env.choose("What do you want to do?", &offers, FLAG)?];
        match choice {
            Choice::Stop => return Err(CliError::Declined),
            Choice::Hide => {
                set(env, &mut daemon, &status, true, None).await?;
                env.note("The list is hidden. `murmur setup` shows it again.");
                return Ok(exit::OK);
            }
            choice => {
                let result = chosen(env, &mut daemon, (&status, &step), choice).await;
                told(env, result)?;
            }
        }
    }
}

/// What can be added to a room that works, in one list. Nobody has to.
async fn rest(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let status = daemon.status().await?;
    if let Some(program) = env.program {
        let extras = (program.extras)();
        let page = welcome::last_page(&env.err_look(), &status, &extras);
        env.note(&format!("\n{page}"));
    }
    env.note("\nYour room works. `murmur` shows what is there and what waits for you.");
    loop {
        let status = daemon.status().await?;
        let Some(guide) = Guide::of(&status) else {
            return Ok(exit::OK);
        };
        let open = |step: &GuideStep| step.is_extra && step.mark != GuideMark::Done;
        let steps: Vec<_> = guide.steps.into_iter().filter(open).collect();
        if steps.is_empty() || !env.can_ask() {
            return Ok(exit::OK);
        }
        let mut offers = vec![Offer::new(
            "Nothing now",
            "`murmur setup` shows this list again.",
        )];
        offers.extend(steps.iter().map(|step| Offer::new(step.title, step.why)));
        let place = env.choose("Do you want to add something?", &offers, FLAG)?;
        let Some(step) = place.checked_sub(1).and_then(|place| steps.get(place)) else {
            return Ok(exit::OK);
        };
        let result = add(env, daemon, &status, step).await;
        told(env, result)?;
    }
}

/// The step is still there after an error, and can be tried again.
fn told(env: &mut Env, result: Result<(), CliError>) -> Result<(), CliError> {
    match result {
        Err(error @ (CliError::Interrupted | CliError::Declined)) => Err(error),
        Err(error) => {
            env.warn(&error.failure());
            Ok(())
        }
        Ok(()) => Ok(()),
    }
}

async fn add(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    step: &GuideStep,
) -> Result<(), CliError> {
    let look = env.err_look();
    match (step.step, env.program) {
        (Step::Pin, _) => return pin::run(env, args::Pin::Set).await.map(|_| ()),
        (Step::Keys, Some(program)) => return (program.hotkeys)(env),
        (Step::Machines | Step::Agents | Step::Roles | Step::Passing, _) => {}
        _ => {
            let command = format!("Run `{}`. It leads you.", command(step.step));
            env.note(&format!("\n{}{command}", how(&look, step)));
            return Ok(());
        }
    }
    env.note(&format!("\n{}", how(&look, step)));
    let (offers, choices) = offers(step, true);
    let choice = choices[env.choose("What do you want to do?", &offers, FLAG)?];
    chosen(env, daemon, (status, step), choice).await
}

async fn chosen(
    env: &mut Env,
    daemon: &mut Daemon,
    (status, step): (&Status, &GuideStep),
    choice: Choice,
) -> Result<(), CliError> {
    match choice {
        Choice::Do => act(env, daemon, status, step).await,
        Choice::Other if step.step == Step::Passing => auto(env, status).await,
        Choice::Other => members::add_now(env, daemon).await,
        Choice::Skip => {
            let hidden = status.guide.as_ref().is_some_and(|facts| facts.hidden);
            set(env, daemon, status, hidden, Some(step.step)).await
        }
        Choice::Look | Choice::Back | Choice::Stop | Choice::Hide => Ok(()),
    }
}

/// `is_rest`: the room works already, so there is a list to go back to.
fn offers(step: &GuideStep, is_rest: bool) -> (Vec<Offer>, Vec<Choice>) {
    let mut all = Vec::new();
    match step.step {
        Step::Machines => all.push((
            Choice::Do,
            "Wait for the other machine",
            "murmur notices it when it is in the room.",
        )),
        Step::Passing => {
            all.push((
                Choice::Do,
                "Keep Ask",
                "You read each message first. The work waits until you answer.",
            ));
            all.push((
                Choice::Other,
                "Use Auto",
                "Messages arrive immediately, and the work goes on. Auto needs a PIN.",
            ));
        }
        Step::Talk => {
            let about = match step.action {
                Some(START) => "You choose its folder. murmur opens it in a window.",
                _ => "The answer shows that all works.",
            };
            all.extend(step.action.map(|action| (Choice::Do, action, about)));
            let about = "A Claude session that runs on this machine now.";
            all.extend(step.other.map(|other| (Choice::Other, other, about)));
        }
        _ => all.extend(step.action.map(|action| (Choice::Do, action, ""))),
    }
    if matches!(
        step.step,
        Step::Net | Step::Agents | Step::Roles | Step::Talk
    ) {
        let about = "After you did it on another machine or in another window.";
        all.push((Choice::Look, "Look again", about));
    }
    if step.can_skip {
        all.push((Choice::Skip, "Skip", "You can do it later."));
    }
    if is_rest {
        all.push((Choice::Back, "Back", "To the list of what you can add."));
    } else {
        all.push((
            Choice::Stop,
            "Stop here",
            "`murmur setup` goes on from here.",
        ));
        all.push((
            Choice::Hide,
            "Stop, and hide the list",
            "`murmur status` then does not name the next step.",
        ));
    }
    let choices = all.iter().map(|(choice, ..)| *choice).collect();
    let offers = all.iter().map(|(_, name, about)| Offer::new(*name, *about));
    (offers.collect(), choices)
}

async fn set(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    hidden: bool,
    skip: Option<Step>,
) -> Result<(), CliError> {
    let facts = status.guide.clone().unwrap_or_default();
    let mut skipped = facts.skipped;
    skipped.extend(skip);
    let request = Request::Arrange(ArrangeAsk::SetGuide { hidden, skipped });
    daemon.perform(env, &request).await.map(|_| ())
}

async fn act(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    step: &GuideStep,
) -> Result<(), CliError> {
    match step.step {
        Step::Machines => {
            let before = status.machines.len();
            let text = "Waiting for the other machine. Ctrl+C stops";
            wait(env, daemon, text, |status| status.machines.len() > before).await?;
            done(env, "The other machine is in the room.");
            Ok(())
        }
        Step::Roles if step.action == Some("Choose the lead") => {
            let agent = choose(env, status, "Which one leads?")?;
            let text = format!("{agent} is the lead of this room now.");
            daemon.perform(env, &Request::SetLead { agent }).await?;
            done(env, &text);
            Ok(())
        }
        Step::Roles if step.action == Some("Choose a worker") => {
            let agent = choose(env, status, "Which one is a worker?")?;
            let known = status.settings.agents.iter();
            let known = known.filter(|one| one.agent == agent);
            let known = known.flat_map(|one| &one.roles);
            let mut roles: Vec<_> = known.map(|role| word(*role)).collect();
            roles.push(RoleWord::Worker);
            let writer = Writer::default();
            rooms::role(env, &agent.to_string(), &roles, &writer).await?;
            Ok(())
        }
        Step::Agents | Step::Roles => members::add_now(env, daemon).await,
        Step::Passing => approve(env, "ask").await,
        Step::Talk if step.action == Some(START) => first::start(env, daemon, status).await,
        Step::Talk => first::talk(env, daemon, status).await,
        _ => Ok(()),
    }
}

fn word(role: WorkRole) -> RoleWord {
    match role {
        WorkRole::Worker => RoleWord::Worker,
        WorkRole::Reviewer => RoleWord::Reviewer,
    }
}

fn done(env: &mut Env, text: &str) {
    let tick = env.err_look().paint(Tone::Good, "✓");
    env.note(&format!("{tick} {text}"));
}

/// The lead is left out, since it cannot be the worker as well.
fn choose(env: &mut Env, status: &Status, question: &str) -> Result<Address, CliError> {
    let agents = status.settings.agents.iter().map(|one| &one.agent);
    let agents: Vec<_> = agents
        .filter(|agent| status.lead.as_ref() != Some(*agent))
        .collect();
    let offers: Vec<_> = agents
        .iter()
        .map(|agent| Offer::new(agent.to_string(), ""))
        .collect();
    let place = env.choose(question, &offers, FLAG)?;
    Ok(agents[place].clone())
}

async fn approve(env: &mut Env, policy: &str) -> Result<(), CliError> {
    let command = args::Policy::Set {
        policy: policy.into(),
        target: Target {
            target: Some("@all".into()),
        },
        asker: Asker::default(),
    };
    policy::run(env, Some(command)).await.map(|_| ())
}

async fn auto(env: &mut Env, status: &Status) -> Result<(), CliError> {
    if !status.pin_set {
        env.note("Auto needs a PIN. It proves that you decide, and not a program.");
        pin::run(env, args::Pin::Set).await?;
    }
    approve(env, "auto").await
}

async fn wait(
    env: &mut Env,
    daemon: &mut Daemon,
    text: &str,
    is_so: impl Fn(&Status) -> bool,
) -> Result<(), CliError> {
    env.busy(text);
    let result = or_interrupted(async {
        while !is_so(&daemon.status().await?) {
            sleep(PAUSE).await;
        }
        Ok(())
    })
    .await;
    env.talk.rest();
    result
}
