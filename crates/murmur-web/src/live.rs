//! Live updates, as server-sent events.

use std::{sync::Arc, time::Duration};

use http_body_util::{
    BodyExt,
    channel::{Channel, Sender},
};
use hyper::body::Bytes;
use tokio::{
    sync::{broadcast::error::RecvError, oneshot},
    time::MissedTickBehavior,
};

use crate::{
    WebError,
    hub::Hub,
    phones::{Paired, Phones},
    respond::{Response, with_body},
};

/// The page treats the connection as lost after missing two of these.
const BEAT: Duration = Duration::from_secs(15);
const BEAT_EVENT: &[u8] = b"data: {\"activity\":\"beat\"}\n\n";
/// Makes a page that fell behind load everything again.
const RELOAD_EVENTS: &[u8] =
    b"data: {\"activity\":\"status_changed\"}\n\ndata: {\"activity\":\"history_changed\"}\n\n";

pub(crate) fn open(
    hub: &Arc<Hub>,
    phones: &Phones,
    mut paired: Paired,
) -> Result<Response, WebError> {
    // Follows before anything is sent, so the page misses nothing after that.
    let updates = hub.follow();
    let replaced = phones
        .open_stream(&paired.name)
        .ok_or(WebError::NotPaired)?;
    let (sender, body) = Channel::new(8);
    tokio::spawn(async move {
        // Dropping the unfinished future drops the sender, which ends the body.
        tokio::select! {
            () = feed(sender, updates, replaced) => {}
            _ = paired.revoked.changed() => {}
        }
    });
    Ok(with_body("text/event-stream", body.boxed_unsync()))
}

async fn feed(
    mut sender: Sender<Bytes, std::io::Error>,
    mut updates: tokio::sync::broadcast::Receiver<crate::hub::Update>,
    mut replaced: oneshot::Receiver<()>,
) {
    let mut beat = tokio::time::interval(BEAT);
    beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let event = tokio::select! {
            _ = &mut replaced => return,
            // The first beat is immediate and tells the page it is connected.
            _ = beat.tick() => Bytes::from_static(BEAT_EVENT),
            update = updates.recv() => match update {
                Ok(update) => match serde_json::to_string(&update) {
                    Ok(json) => format!("data: {json}\n\n").into(),
                    Err(_) => continue,
                },
                Err(RecvError::Lagged(_)) => Bytes::from_static(RELOAD_EVENTS),
                Err(RecvError::Closed) => return,
            },
        };
        // A phone that stopped reading would otherwise hold this forever.
        let sent = tokio::time::timeout(BEAT * 2, sender.send_data(event)).await;
        if !matches!(sent, Ok(Ok(()))) {
            return;
        }
    }
}
