//! The list of what a room still needs, at the end of setup: `murmur_proto::Guide`, which
//! the window and the page show with the same words. At a terminal it leads from step to
//! step, and each step is one that another command does as well.

use std::time::Duration;

use murmur_core::{Address, Recipient};
use murmur_proto::{
    ArrangeAsk, GUIDE, Guide, GuideMark, GuideStep, Request, Sender, Status, Step, WorkRole,
};
use tokio::time::sleep;

use super::{Outcome, members, pin, policy, rooms, send};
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
const FIRST_WORDS: &str = "Say in one sentence what is in your folder.";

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
    text += &format!("\n{}", look.heading("If you want"));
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
    let guide = Guide::of(status).filter(Guide::is_on_home)?;
    guide.now().map(|step| step.title)
}

fn command(step: Step) -> &'static str {
    match step {
        Step::Keys => "murmur hotkeys install",
        Step::Phone => "murmur web pair",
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
    Auto,
    Look,
    Skip,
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
    let mut is_first = true;
    loop {
        let status = daemon.status().await?;
        let Some(guide) = Guide::of(&status) else {
            return Ok(exit::OK);
        };
        let now = guide.now().cloned();
        let look = env.err_look();
        match &now {
            Some(step) if !is_first => {
                let progress = look.paint(Tone::Quiet, &guide.progress());
                env.note(&format!(
                    "\n{progress}\n{}{}",
                    heading(&look, step, "→"),
                    how(&look, step)
                ));
            }
            _ => env.note(&format!("\n{}", view(&look, &guide))),
        }
        is_first = false;
        let Some(step) = now else {
            env.note("Your room works. `murmur` shows what is there and what waits for you.");
            return Ok(exit::OK);
        };
        if !env.can_ask() {
            return Ok(exit::OK);
        }
        let (offers, choices) = offers(&step);
        let choice = choices[env.choose("What do you want to do?", &offers, FLAG)?];
        let result = match choice {
            Choice::Stop => return Err(CliError::Declined),
            Choice::Hide => {
                set(env, &mut daemon, &status, true, None).await?;
                env.note("The list is hidden. `murmur setup` shows it again.");
                return Ok(exit::OK);
            }
            Choice::Skip => set(env, &mut daemon, &status, guide.hidden, Some(step.step)).await,
            Choice::Look => Ok(()),
            Choice::Auto => auto(env, &status).await,
            Choice::Do => act(env, &mut daemon, &status, &step).await,
        };
        match result {
            Ok(()) => {}
            Err(error @ (CliError::Interrupted | CliError::Declined)) => return Err(error),
            // The step is still there, and can be tried again.
            Err(error) => env.warn(&error.failure()),
        }
    }
}

fn offers(step: &GuideStep) -> (Vec<Offer>, Vec<Choice>) {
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
                Choice::Auto,
                "Use Auto",
                "Messages arrive immediately, and the work goes on. Auto needs a PIN.",
            ));
        }
        // A new one has a command of its own, which the step names.
        _ if step.action == Some("New agent") => all.push((Choice::Do, "Add a running Claude", "")),
        _ => all.extend(step.action.map(|action| (Choice::Do, action, ""))),
    }
    if matches!(step.step, Step::Agents | Step::Roles | Step::Talk) {
        let about = "After you did it on another machine or in another window.";
        all.push((Choice::Look, "Look again", about));
    }
    if step.can_skip {
        all.push((Choice::Skip, "Skip", "You can do it later."));
    }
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
        Step::Talk => talk(env, daemon, status).await,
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

async fn talk(env: &mut Env, daemon: &mut Daemon, status: &Status) -> Result<(), CliError> {
    let to = match &status.lead {
        Some(lead) => lead.clone(),
        None => choose(env, status, "Who gets the message?")?,
    };
    let prompt = format!("Your message to {to} [{FIRST_WORDS}] ");
    let text = env.ask_line(&prompt, "a message", FLAG)?;
    let text = match text.trim() {
        "" => FIRST_WORDS.into(),
        text => text.to_owned(),
    };
    let request = Request::Send {
        from: Sender::User,
        to: Recipient::Agent(to.clone()),
        text,
        files: Vec::new(),
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: true,
    };
    send::deliver(env, daemon, &request).await?;
    let waiting = format!("Waiting for the answer of {to}. Ctrl+C stops");
    let has_talked = |status: &Status| status.guide.as_ref().is_some_and(|guide| guide.talked);
    wait(env, daemon, &waiting, has_talked).await?;
    done(env, "The answer came. `murmur history` shows it.");
    Ok(())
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
