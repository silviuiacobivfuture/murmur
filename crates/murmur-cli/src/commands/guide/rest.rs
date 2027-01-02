//! What can be added to a room that works, in one list.

use murmur_proto::{Guide, GuideMark, GuideStep, Status, Step};

use super::{FLAG, chosen, command, how, offers, told};
use crate::{
    CliError, Env, args,
    commands::{Outcome, pin, welcome},
    daemon::Daemon,
    error::exit,
    prompt::Offer,
};

/// Nobody has to take anything of it.
pub(super) async fn offer(env: &mut Env, daemon: &mut Daemon) -> Outcome {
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
