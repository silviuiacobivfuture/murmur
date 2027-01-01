//! What other people let this Human see of their agents. This machine asks theirs again
//! and again and keeps the last answer, so that all screens show the same.
//!
//! It is kept in memory only: after the end of the access nothing of it stays here.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use murmur_core::MachineId;
use murmur_proto::{
    Activity, GuestAnswer, GuestAsk, PeerAnswer, PeerAsked, SharedState, SharedView,
};
use tokio::{task::JoinSet, time::sleep};

use super::far;
use crate::{
    house::House,
    hub::{Hub, lock, now},
};

/// Short enough to answer a question of Claude in time, and little work for both.
const EVERY: Duration = Duration::from_secs(3);

/// By machine, as it was at the last look.
pub(crate) type Borrowed = BTreeMap<MachineId, SharedView>;

pub(crate) async fn run(house: Arc<House>) {
    loop {
        sleep(EVERY).await;
        let mut looks = JoinSet::new();
        for place in house.rooms() {
            let hub = place.hub.clone();
            looks.spawn(async move { look(&hub).await });
        }
        // One that is slow delays the next look, and never piles up.
        while looks.join_next().await.is_some() {}
    }
}

/// Asks every machine that somebody shares with this Human, all at once.
pub(crate) async fn look(hub: &Arc<Hub>) {
    let wanted = hub.with(|active| {
        let engine = &active.engine;
        let mut wanted = Vec::new();
        let names: BTreeMap<_, _> = engine.machines().into_iter().collect();
        for (human, share) in engine.shares_got() {
            // An ended one is still listed, without what it showed.
            let is_over = share.until.is_some_and(|until| until <= now());
            for machine in share.machines {
                if let Some(name) = names.get(&machine) {
                    wanted.push((machine, name.clone(), engine.human_name(human), is_over));
                }
            }
        }
        Ok::<_, crate::DaemonError>(wanted)
    });
    let wanted = wanted.unwrap_or_default();
    if wanted.is_empty() && lock(&hub.borrowed).is_empty() {
        return;
    }
    let mut asked = JoinSet::new();
    for (id, machine, human, is_over) in wanted {
        let hub = hub.clone();
        asked.spawn(async move {
            let state = match is_over {
                true => SharedState::Ended,
                false => ask(&hub, id).await,
            };
            (
                id,
                SharedView {
                    human,
                    machine,
                    state,
                },
            )
        });
    }
    let mut found = Borrowed::new();
    while let Some(Ok((id, view))) = asked.join_next().await {
        found.insert(id, view);
    }
    let is_news = {
        let mut held = lock(&hub.borrowed);
        let is_news = !is_same(&held, &found);
        *held = found;
        is_news
    };
    if is_news {
        hub.tell(Activity::StatusChanged);
    }
}

async fn ask(hub: &Hub, machine: MachineId) -> SharedState {
    let ask = PeerAsked::Guest(GuestAsk::Look { before: None });
    match far::ask(hub, machine, &ask, None).await {
        Ok(PeerAnswer::Guest(GuestAnswer::View(view))) => SharedState::Open(view),
        Ok(PeerAnswer::Guest(GuestAnswer::Refused(_))) => SharedState::Ended,
        _ => SharedState::Away,
    }
}

/// The clock of the other machine always differs, and is no news.
fn is_same(one: &Borrowed, two: &Borrowed) -> bool {
    let plain = |view: &SharedView| {
        let mut view = view.clone();
        if let SharedState::Open(open) = &mut view.state {
            open.now = 0;
        }
        view
    };
    one.len() == two.len()
        && one
            .iter()
            .zip(two)
            .all(|((a, one), (b, two))| a == b && plain(one) == plain(two))
}
