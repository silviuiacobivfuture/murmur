//! Hands messages to an agent, and finds out whether they arrived.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_client::ClientError;
use murmur_proto::{Asked, EntryId, Failure, Item, Reply, Request};
use tokio::time::{sleep, timeout};

use crate::{
    DaemonError,
    hub::{Hub, lock, now},
    lines::Lines,
    presence, start, tasks,
};

/// A client that stays connected and silent for this long has its messages.
const GRACE: Duration = Duration::from_millis(500);

/// Messages written to a client that may not have read them yet. Until this is
/// dropped, no other client gets them.
pub(crate) struct Handed {
    hub: Arc<Hub>,
    claude_session: String,
    ids: Vec<EntryId>,
    /// About tasks, which is in no entry.
    news: Option<Box<tasks::News>>,
}

impl Handed {
    fn confirm(mut self) {
        let delivered = |engine: &mut murmur_engine::Engine| {
            engine.delivered(&self.claude_session, &self.ids, now())
        };
        let news = self.news.take();
        let told = news.map_or(Ok(()), |news| news.confirm(&self.hub));
        if let Err(error) = self.hub.update(delivered).and(told) {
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
    let (items, news) = hub.with(|active| {
        let mut items = active.engine.ready(claude_session, waking)?;
        let mut news = tasks::news(hub, active, claude_session, waking);
        items.extend(news.as_ref().map(|news| news.item.clone()));
        let mut handing = lock(&hub.handing);
        items.retain(|item| handing.insert(item.id));
        news = news.filter(|news| items.iter().any(|item| item.id == news.item.id));
        Ok::<_, DaemonError>((items, news))
    })?;
    let handed = Handed {
        hub: hub.clone(),
        claude_session: claude_session.to_owned(),
        ids: items.iter().map(|item| item.id).collect(),
        news: news.map(Box::new),
    };
    Ok((items, handed))
}

/// Reads the next request. It also shows what became of `handed`: any request
/// means that the client read its messages, usually `Received`. If it ends
/// without one, they stay ready.
pub(crate) async fn next_request(
    lines: &mut Lines,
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
    lines: &mut Lines,
    claude_session: String,
) -> Result<Option<Handed>, ClientError> {
    let waiting = Waiting::begin(&hub.waits, &claude_session, hub.next_id());
    let mut changes = hub.changes.subscribe();
    hub.changed();
    loop {
        changes.borrow_and_update();
        if !waiting.is_newest() {
            lines.write(&Reply::Items { items: vec![] }).await?;
            return Ok(None);
        }
        match take(hub, &claude_session, true) {
            Ok((items, _)) if items.is_empty() => {}
            Ok((items, handed)) => {
                lines.write(&Reply::Items { items }).await?;
                return Ok(Some(handed));
            }
            Err(error) => {
                lines.write(&Reply::Failed(Failure::from(&error))).await?;
                return Ok(None);
            }
        }
        tokio::select! {
            _ = changes.changed() => {}
            // News about tasks can wait for their time, see `tasks::has_news`.
            () = sleep(hub.board.look()) => {}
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
