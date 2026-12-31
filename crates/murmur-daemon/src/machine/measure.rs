//! Measures this machine, seldom or often.

use std::{sync::Arc, time::Duration};

use murmur_client::instances::{is_running, notes};
use murmur_core::Label;
use murmur_machine::Meter;
use murmur_proto::{LIVE_EVERY_MILLIS, MAX_POINTS, POINT_EVERY_MILLIS};
use tokio::{
    task::block_in_place,
    time::{Instant, sleep, sleep_until},
};

use super::warn;
use crate::{
    house::House,
    hub::{lock, now},
};

const EVERY: Duration = Duration::from_millis(LIVE_EVERY_MILLIS);
/// The first look at processes only counts, and the next one tells how busy they are.
const FIRST: Duration = Duration::from_millis(500);
const POINT: Duration = Duration::from_millis(POINT_EVERY_MILLIS);

pub(crate) async fn run(house: Arc<House>) {
    let hub = house.first().hub.clone();
    let state = &hub.fleet.gauges;
    let _ = state.folder.set(house.folder.clone());
    state.warnings.load(&house.folder);
    let mut meter = block_in_place(Meter::default);
    let mut is_live = false;
    let mut number = 0;
    let mut point = Instant::now() + POINT;
    loop {
        if Instant::now() >= point {
            // A machine that slept has no points for that time.
            point = Instant::now() + POINT;
            let (found, reading) = block_in_place(|| meter.point(now()));
            {
                let mut history = lock(&state.history);
                history.push_back(found);
                while history.len() > MAX_POINTS {
                    history.pop_front();
                }
            }
            warn::check(&house, &reading);
        }
        if !state.is_watched() {
            if is_live {
                is_live = false;
                meter.rest();
                state.live.send_replace(None);
            }
            tokio::select! {
                () = sleep_until(point) => {}
                () = state.wake.notified() => {}
            }
            continue;
        }
        let began = Instant::now();
        if !is_live {
            is_live = true;
            block_in_place(|| meter.watch());
            sleep(FIRST).await;
        }
        number += 1;
        let live = block_in_place(|| meter.live(number, now(), &claudes(&house)));
        state.live.send_replace(Some(Arc::new(live)));
        sleep_until(began + EVERY).await;
    }
}

/// The process of each agent on this machine, in all rooms.
fn claudes(house: &House) -> Vec<(u32, Label)> {
    let notes = notes(&house.socket).into_iter();
    let agent = |(id, note): (u32, murmur_client::instances::Note)| {
        // A number can be used again. On macOS it takes a program to ask, which
        // `presence` does often enough.
        let began = note.started.as_deref()?;
        if !cfg!(target_os = "macos") && is_running(id, began) != Some(true) {
            return None;
        }
        let room = house.room_with(&note.claude_session)?;
        let address = room
            .hub
            .with(|active| active.engine.address(&note.claude_session));
        Some((id, address.ok()?.agent))
    };
    notes.filter_map(agent).collect()
}
