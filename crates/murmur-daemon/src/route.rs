//! Finds the agent for a message that the Human wrote without an address.
//!
//! This is the quick way. The other one is `router`, an agent that runs and can ask back.
//!
//! It only chooses. The client sends the Human's own words with `Request::Send`, in
//! the room that was chosen and with the PIN of that one, so nothing here can write to
//! an agent. `candidates` collects who can get a message, and `choice` asks Claude.

pub(crate) mod candidates;
mod choice;

use murmur_proto::{Failure, MAX_PLACES, Reply, RouteAsk, Routed};
use serde::{Deserialize, Serialize};

pub(crate) use self::candidates::Candidate;
use crate::{
    DaemonError, RouteError, clients::By, house::House, profile::ROUTER, router, start::FindClaude,
};

/// Any program here may ask, and each question costs something.
pub(crate) const AT_ONCE: usize = 3;

/// Belongs to this machine, whatever rooms it is in.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    always_ask: bool,
}

pub(crate) async fn handle(house: &House, ask: RouteAsk, by: &By) -> Result<Reply, DaemonError> {
    match ask {
        RouteAsk::Find { text, files } => {
            let routed = find(house, &text, &files).await?;
            router::need(house, by.is_agent);
            Ok(Reply::Routed(routed))
        }
        RouteAsk::Show => Ok(Reply::Router {
            always_ask: always_asks(house)?,
            router: router::info(&house.first().hub),
        }),
        RouteAsk::Set { always_ask } => {
            house.profile()?.save(ROUTER, &Kept { always_ask })?;
            Ok(Reply::Done)
        }
        ask => router::handle(house, ask, by.is_agent).await,
    }
}

pub(crate) fn always_asks(house: &House) -> Result<bool, DaemonError> {
    let kept: Option<Kept> = house.profile()?.load(ROUTER)?;
    Ok(kept.unwrap_or_default().always_ask)
}

async fn find(house: &House, text: &str, files: &[String]) -> Result<Routed, DaemonError> {
    if text.trim().is_empty() && files.is_empty() {
        return Err(RouteError::Empty.into());
    }
    let always_ask = always_asks(house)?;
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
    choice::ask(find, &choice::input(text, files, all, &recent), all.len()).await
}
