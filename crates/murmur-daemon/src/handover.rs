//! Hands messages to an agent, and finds out whether they arrived.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_client::{ClientError, Lines, Stream};
use murmur_proto::{Asked, EntryId, Failure, Item, Reply, Request};
use tokio::time::timeout;

use crate::{
    DaemonError,
    hub::{Hub, lock, now},
    presence, start,
};

/// A client that stays connected and silent for this long has its messages.
const GRACE: Duration = Duration::from_millis(500);
/// How long a client may leave a reply unread.
const PATIENCE: Duration = Duration::from_secs(30);

/// Messages written to a client that may not have read them yet. Until this is
/// dropped, no other client gets them.
pub(crate) struct Handed {
    hub: Arc<Hub>,
    claude_session: String,
    ids: Vec<EntryId>,
}

impl Handed {
    fn confirm(self) {
        let delivered = |engine: &mut murmur_engine::Engine| {
            engine.delivered(&self.claude_session, &self.ids, now())
        };
        if let Err(error) = self.hub.update(delivered) {
            self.hub.problem(&error);
        }
    }
}

impl Drop for Handed {
    fn drop(&mut self) {
        if self.ids.is_empty() {
            return;
        }
        let mut handing = lock(&self.hub.handing);
        for id in &self.ids {
            handing.remove(id);
        }
        drop(handing);
        self.hub.changed();
    }
}

/// Takes the messages that are ready and not being handed to someone else.
pub(crate) fn take(
    hub: &Arc<Hub>,
    claude_session: &str,
    waking: bool,
) -> Result<(Vec<Item>, Handed), DaemonError> {
    // Under the engine's lock, or a message confirmed in between would be
    // handed over twice.
    let items = hub.with(|active| {
        let mut items = active.engine.ready(claude_session, waking)?;
        let mut handing = lock(&hub.handing);
        items.retain(|item| handing.insert(item.id));
        Ok::<_, DaemonError>(items)
    })?;
    let handed = Handed {
        hub: hub.clone(),
        claude_session: claude_session.to_owned(),
        ids: items.iter().map(|item| item.id).collect(),
    };
    Ok((items, handed))
}

/// Reads the next request. It also shows what became of `handed`: any request
/// means that the client read its messages, usually `Received`. If it ends
/// without one, they stay ready.
pub(crate) async fn next_request(
    lines: &mut Lines<Stream>,
    handed: Option<Handed>,
) -> Result<Option<Asked>, ClientError> {
    let read = lines.read();
    tokio::pin!(read);
    if let Some(handed) = handed {
        match timeout(GRACE, &mut read).await {
            Ok(Ok(Some(request))) => {
                handed.confirm();
                return Ok(Some(request));
            }
            Ok(ended) => return ended,
            Err(_) => handed.confirm(),
        }
    }
    read.await
}

/// Sends a reply. A client that stops reading is dropped after a while, so
/// that it cannot keep its task and its messages forever.
pub(crate) async fn write(lines: &mut Lines<Stream>, reply: &Reply) -> Result<(), ClientError> {
    let written = timeout(PATIENCE, lines.write(reply)).await;
    written.unwrap_or(Err(ClientError::Disconnected))
}

/// Marks the newest wait of an agent, or of a hook with a dialog, until it ends.
pub(crate) struct Waiting<'a> {
    waits: &'a Mutex<HashMap<String, u64>>,
    claude_session: &'a str,
    ticket: u64,
}

impl<'a> Waiting<'a> {
    pub(crate) fn begin(
        waits: &'a Mutex<HashMap<String, u64>>,
        claude_session: &'a str,
        ticket: u64,
    ) -> Self {
        lock(waits).insert(claude_session.to_owned(), ticket);
        Self {
            waits,
            claude_session,
            ticket,
        }
    }

    pub(crate) fn is_newest(&self) -> bool {
        lock(self.waits).get(self.claude_session) == Some(&self.ticket)
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        // Checked and removed under one lock. In between, the agent's next wait
        // could begin, and would be taken for one that was replaced.
        let mut waits = lock(self.waits);
        if waits.get(self.claude_session) == Some(&self.ticket) {
            waits.remove(self.claude_session);
        }
    }
}

/// Answers once there is a message, or a newer wait for the same agent.
pub(crate) async fn wait(
    hub: &Arc<Hub>,
    lines: &mut Lines<Stream>,
    claude_session: String,
) -> Result<Option<Handed>, ClientError> {
    let waiting = Waiting::begin(&hub.waits, &claude_session, hub.next_id());
    let mut changes = hub.changes.subscribe();
    hub.changed();
    loop {
        changes.borrow_and_update();
        if !waiting.is_newest() {
            write(lines, &Reply::Items { items: vec![] }).await?;
            return Ok(None);
        }
        match take(hub, &claude_session, true) {
            Ok((items, _)) if items.is_empty() => {}
            Ok((items, handed)) => {
                write(lines, &Reply::Items { items }).await?;
                return Ok(Some(handed));
            }
            Err(error) => {
                write(lines, &Reply::Failed(Failure::from(&error))).await?;
                return Ok(None);
            }
        }
        tokio::select! {
            _ = changes.changed() => {}
            // The waiting hook ended, usually with its Claude instance.
            _ = lines.read::<Request>() => {
                // Claude Code puts one without a terminal to sleep, which is not
                // the end of it. A hook can also end alone.
                if waiting.is_newest()
                    && !start::hook_ended(hub, &claude_session)
                    && !presence::is_there(hub, &claude_session)
                {
                    let _ = hub.update(|engine| engine.agent_offline(&claude_session, now()));
                }
                return Err(ClientError::Disconnected);
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Time is simulated here, so nothing really waits.
    #[tokio::test(start_paused = true)]
    async fn a_client_that_never_reads_is_dropped() {
        let (ours, _theirs) = Stream::pair().unwrap();
        let mut lines = Lines::new(ours);
        let reply = Reply::Items { items: Vec::new() };
        let started = tokio::time::Instant::now();
        let mut written = 0;
        while write(&mut lines, &reply).await.is_ok() {
            written += 1;
            assert!(written < 1_000_000);
        }
        assert!(written > 0);
        assert!(started.elapsed() < PATIENCE * 2);
    }

    /// An agent whose wait is taken for a replaced one stops listening.
    #[test]
    fn a_wait_that_begins_while_another_ends_is_kept() {
        let waits = Mutex::default();
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for round in 0..50_000 {
                let old = Waiting::begin(&waits, "s", round * 2);
                let ending = scope.spawn(|| {
                    start.wait();
                    drop(old);
                });
                start.wait();
                let new = Waiting::begin(&waits, "s", round * 2 + 1);
                ending.join().unwrap();
                assert!(new.is_newest(), "round {round}");
            }
        });
        assert!(lock(&waits).is_empty());
    }
}
