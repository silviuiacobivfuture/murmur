//! Finds the agent for a message that the Human wrote without an address.
//!
//! This is the quick way. The other one is `router`, an agent that runs and can ask back.
//!
//! It only chooses. The client sends the Human's own words with `Request::Send`, in
//! the room that was chosen and with the PIN of that one, so nothing here can write to
//! an agent. `candidates` collects who can get a message, and `choice` asks Claude.

pub(crate) mod candidates;
mod choice;

use murmur_proto::{Failure, MAX_PLACES, Reply, RouteAsk, Routed, Tune};
use serde::{Deserialize, Serialize};

pub(crate) use self::candidates::Candidate;
use crate::{
    DaemonError, RouteError,
    clients::By,
    drive,
    house::House,
    profile::ROUTER,
    router,
    start::{FindClaude, check_model},
};

/// Any program here may ask, and each question costs something.
pub(crate) const AT_ONCE: usize = 3;

/// Belongs to this machine, whatever rooms it is in.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    always_ask: bool,
    tune: Tune,
}

pub(crate) async fn handle(house: &House, ask: RouteAsk, by: &By) -> Result<Reply, DaemonError> {
    match ask {
        RouteAsk::Find { text, files } => {
            let routed = find(house, &text, &files).await?;
            router::need(house, by.is_agent);
            if !by.is_agent {
                router::found(house, &text, &routed);
            }
            Ok(Reply::Routed(routed))
        }
        RouteAsk::Show => {
            let (always_ask, tune) = settings(house)?;
            let router = router::info(&house.first().hub);
            Ok(Reply::Router {
                always_ask,
                tune,
                router,
            })
        }
        RouteAsk::Set { always_ask } => {
            let kept = Kept {
                always_ask,
                ..kept(house)?
            };
            house.profile()?.save(ROUTER, &kept)?;
            Ok(Reply::Done)
        }
        RouteAsk::Tune { tune } => {
            if let Some(model) = &tune.model {
                check_model(model)?;
            }
            let kept = Kept {
                tune,
                ..kept(house)?
            };
            house.profile()?.save(ROUTER, &kept)?;
            // Saved first: what fails here counts from the next start.
            if let Some(group) = house.group() {
                drive::of_router(&group.hub, &router::tune(&kept.tune))?;
            }
            Ok(Reply::Done)
        }
        ask => router::handle(house, ask, by.is_agent).await,
    }
}

fn kept(house: &House) -> Result<Kept, DaemonError> {
    let kept: Option<Kept> = house.profile()?.load(ROUTER)?;
    Ok(kept.unwrap_or_default())
}

/// Whether the Human sees each address first, and the model and effort that choose it.
pub(crate) fn settings(house: &House) -> Result<(bool, Tune), DaemonError> {
    let Kept { always_ask, tune } = kept(house)?;
    Ok((always_ask, tune))
}

async fn find(house: &House, text: &str, files: &[String]) -> Result<Routed, DaemonError> {
    if text.trim().is_empty() && files.is_empty() {
        return Err(RouteError::Empty.into());
    }
    let (always_ask, _) = settings(house)?;
    let all = tokio::task::block_in_place(|| candidates::all(house));
    let (chosen, sure, failure) = match all.as_slice() {
        [] => return Err(RouteError::Nobody.into()),
        [_] => (vec![0], true, None),
        _ => match choose(house, text, files, &all).await {
            Ok((chosen, sure)) => (chosen, sure, None),
            // The Human can still choose.
            Err(error) => (Vec::new(), false, Some(Failure::from(&error))),
        },
    };
    let is_chosen = !chosen.is_empty();
    // They are in order: who leads comes first.
    let chosen = if is_chosen {
        chosen
    } else {
        (0..all.len()).collect()
    };
    let places = chosen.into_iter().take(MAX_PLACES);
    Ok(Routed {
        places: places.map(|index| all[index].place.clone()).collect(),
        sure: sure && is_chosen && !always_ask,
        failure,
    })
}

/// The best ones by their index in `all`, and whether the first is certain.
async fn choose(
    house: &House,
    text: &str,
    files: &[String],
    all: &[Candidate],
) -> Result<(Vec<usize>, bool), DaemonError> {
    let find: &FindClaude = house.find_claude.as_ref().ok_or(RouteError::NoClaude)?;
    let recent = tokio::task::block_in_place(|| candidates::recent(house));
    let _place = house.routing.acquire().await;
    let input = choice::input(text, files, all, &recent);
    choice::ask(find, &kept(house)?.tune, &input, all.len()).await
}
