//! Hands messages to an agent, and finds out whether they arrived.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use murmur_client::ClientError;
use murmur_proto::{Asked, EntryId, Failure, Item, Reply, Request};
use tokio::time::sleep;

use crate::{
    DaemonError,
    hub::{Active, Hub, lock, now},
    limits,
    lines::Lines,
    presence, start, tasks,
};

/// Messages written to a client that may not have read them yet. Until this is
/// dropped, no other client gets them.
pub(crate) struct Handed {
    hub: Arc<Hub>,
    claude_session: String,
    ids: Vec<EntryId>,
    /// About tasks, which is in no entry.
    news: Option<Box<tasks::News>>,
    /// What a new lead has to know, instead of messages.
    is_summary: bool,
    /// The Human wrote one of them, and limits count from there.
    is_word: bool,
}

impl Handed {
    pub(crate) fn summary(hub: &Arc<Hub>, claude_session: &str) -> Self {
        Self {
            hub: hub.clone(),
            claude_session: claude_session.to_owned(),
            ids: vec![],
            news: None,
            is_summary: true,
            is_word: false,
        }
    }

    fn confirm(mut self, next: &Request) {
        if self.is_summary {
            // Hooks before 0.4.0 never say that they have it, and ask for other
            // things before they show it. It is better if they get it again.
            if *next == Request::Received {
                let confirm = |active: &mut Active| {
                    start::summary::confirm(&active.engine, &self.claude_session)
                };
                if let Err(error) = self.hub.with(confirm) {
                    self.hub.problem(&error);
                }
            }
            return;
        }
        let delivered = |engine: &mut murmur_engine::Engine| {
            if self.is_word {
                limits::word(engine, &self.claude_session)?;
            }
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
        let stops = limits::stops(hub, active, claude_session, waking, &mut items);
        let mut news = tasks::news(hub, active, claude_session, (waking, stops));
        // News alone begins a turn too, which one agent too many must not do.
        if waking && !stops && items.is_empty() && news.is_some() {
            news = news.filter(|_| limits::may_wake(hub, active, claude_session));
        }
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
        is_summary: false,
        is_word: items.iter().any(limits::is_word),
    };
    Ok((items, handed))
}

/// As `take`, for one of the agent's subagents.
pub(crate) fn take_for_subagent(
    hub: &Arc<Hub>,
    claude_session: &str,
    subagent: &str,
) -> Result<(Vec<Item>, Handed), DaemonError> {
    let items = hub.with(|active| {
        let mut items = active.engine.ready_for_subagent(claude_session, subagent)?;
        let mut handing = lock(&hub.handing);
        items.retain(|item| handing.insert(item.id));
        Ok::<_, DaemonError>(items)
    })?;
    let handed = Handed {
        hub: hub.clone(),
        claude_session: claude_session.to_owned(),
        ids: items.iter().map(|item| item.id).collect(),
        news: None,
        is_summary: false,
        is_word: false,
    };
    Ok((items, handed))
}

/// Reads the next request. It also shows what became of `handed`: any request
/// means that the client has its messages, usually `Received`, which every
/// version sends. For a summary only that counts. If it ends without one, they
/// stay ready. How long it is silent says nothing, since it can be slow, or stopped
/// before it shows them.
pub(crate) async fn next_request(
    lines: &mut Lines,
    handed: Option<Handed>,
) -> Result<Option<Asked>, ClientError> {
    let asked: Option<Asked> = lines.read().await?;
    if let (Some(handed), Some(asked)) = (handed, &asked) {
        handed.confirm(&asked.request);
    }
    Ok(asked)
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
