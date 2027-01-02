//! How this machine is on its net, and which other machines of the Human could let it in.
//! murmur only looks: what is missing in Tailscale is done by a person.

use std::{sync::Arc, time::Duration};

use murmur_core::{Diagnostic, Label};
use murmur_proto::{LoginReply, SetupState};
use murmur_tailnet::{Status, TailnetError};
use tokio::{
    task::block_in_place,
    time::{Instant, sleep},
};

use crate::{DaemonError, house::House, hub::lock, own};

/// Somebody sets this machine up now, and waits for what murmur sees.
const SOON: Duration = Duration::from_secs(3);
/// Nothing was new for so long, so nobody waits any more.
const BUSY: Duration = Duration::from_secs(15 * 60);
const LATER: Duration = Duration::from_secs(60);
/// The other machines are asked each time, so less often: every tenth look.
const LOOKS: u32 = 10;

/// What was seen last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Around {
    pub(super) net: Option<SetupState>,
    pub(super) net_name: Option<String>,
    pub(super) elsewhere: Vec<Label>,
    pub(super) looked: bool,
}

fn state(found: &Result<Status, TailnetError>) -> Option<SetupState> {
    match found {
        Ok(status) if status.this.online => Some(SetupState::OnNet),
        Ok(_) => Some(SetupState::NoInternet),
        Err(error) => {
            let now = match error {
                TailnetError::NotConnected(state) => state.as_str(),
                _ => "",
            };
            SetupState::of_net(error.code(), now)
        }
    }
}

/// Whether an agent answered in any room. Then setup is over.
pub(super) fn has_talked(house: &House) -> bool {
    let rooms = house.rooms();
    rooms.iter().any(|room| {
        let talked = room
            .hub
            .with(|active| Ok::<_, DaemonError>(active.engine.has_talked()));
        talked.unwrap_or(false)
    })
}

/// Looks as long as murmur runs, more often while there is something left to set up.
pub(crate) async fn watch(house: Arc<House>) {
    let Some(client) = house.network.client().cloned() else {
        return;
    };
    let journal = house.first().hub.fleet.journal.clone();
    let mut was_over = has_talked(&house);
    let mut count = 0;
    let mut news = Instant::now();
    loop {
        block_in_place(|| journal.take_setup());
        let found = client.status().await;
        let before = lock(&house.around).clone();
        let name = found.as_ref().ok().map(|status| status.tailnet.clone());
        let mut now = Around {
            net: state(&found),
            net_name: name.filter(|name| !name.is_empty()),
            ..before.clone()
        };
        let is_in_room = house.rooms().iter().any(|room| room.hub.is_in_room());
        let has_password = own::info(&house).has_password;
        if is_in_room || has_password {
            (now.elsewhere, now.looked) = (Vec::new(), true);
        } else if now.net.is_some_and(SetupState::is_on_net)
            && (count == 0 || before.net != now.net)
            && let Ok(LoginReply::Found { humans, .. }) = own::find(&house).await
        {
            let machines = humans.into_iter().flat_map(|human| human.machines);
            (now.elsewhere, now.looked) = (machines.collect(), true);
        }
        count = (count + 1) % LOOKS;
        let is_over = has_talked(&house);
        if now != before {
            news = Instant::now();
            *lock(&house.around) = now.clone();
            house.first().hub.changed();
            for room in house.rooms() {
                room.hub.changed();
            }
            if !is_over {
                note(&house, &before, &now, is_in_room || has_password);
            }
        }
        if is_over && !was_over {
            journal.setup(SetupState::Answered);
        }
        was_over = is_over;
        let is_fine = is_over && now.net.is_some_and(SetupState::is_on_net);
        let is_calm = is_fine || news.elapsed() > BUSY;
        sleep(if is_calm { LATER } else { SOON }).await;
    }
}

/// What is new, in the log.
fn note(house: &House, before: &Around, now: &Around, is_in_room: bool) {
    let journal = &house.first().hub.fleet.journal;
    if let Some(net) = now.net.filter(|_| before.net != now.net) {
        journal.setup(net);
    }
    let is_new = (before.looked, &before.elsewhere) != (now.looked, &now.elsewhere);
    if is_new && now.looked && !is_in_room {
        journal.setup(match now.elsewhere.is_empty() {
            true => SetupState::NoneFound,
            false => SetupState::RoomElsewhere,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(online: bool) -> Result<Status, TailnetError> {
        let text = format!(
            r#"{{"BackendState":"Running","Self":{{"HostName":"desk","UserID":1,"Online":{online}}}}}"#
        );
        Status::parse(text.as_bytes())
    }

    #[test]
    fn each_answer_of_tailscale_is_one_state() {
        let off = |state: &str| Err(TailnetError::NotConnected(state.into()));
        for (found, expected) in [
            (status(true), Some(SetupState::OnNet)),
            (status(false), Some(SetupState::NoInternet)),
            (
                Err(TailnetError::NotInstalled),
                Some(SetupState::NoTailscale),
            ),
            (off("NeedsLogin"), Some(SetupState::SignedOut)),
            (off("Stopped"), Some(SetupState::TailscaleOff)),
            (off("NeedsMachineAuth"), Some(SetupState::WaitsForNet)),
            (Err(TailnetError::Unreadable("x".into())), None),
        ] {
            assert_eq!(state(&found), expected);
        }
    }
}
