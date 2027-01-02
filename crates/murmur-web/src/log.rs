//! The screen of the log: its script, which loads once somebody opens it, and the
//! connections on which the murmur password opened the log.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::Duration,
};

use murmur_core::Label;
use murmur_proto::{LOG_OPEN_SECONDS, LogAsk, Reply, Request};
use serde::Deserialize;

use crate::{
    WebError,
    api::parse,
    daemon::{Daemon, unexpected},
    phones::Paired,
    respond::{Response, done, json},
    short::{short_style, without_comments},
    unlocked::{Open, ask, connect},
};

/// A module, like that of the map. Only `start.js` must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/log/words.js"),
    include_str!("../page/log/store.js"),
    include_str!("../page/log/events.js"),
    include_str!("../page/log/lines.js"),
    include_str!("../page/log/machines.js"),
    include_str!("../page/log/reach.js"),
    include_str!("../page/log/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

pub(crate) const STYLE: &str = include_str!("../page/style/log.css");

pub(crate) static SERVED_STYLE: LazyLock<String> = LazyLock::new(|| short_style(STYLE));

/// Other machines have ten seconds to answer.
const PATIENCE: Duration = Duration::from_secs(20);
/// The daemon closes the log itself. This only ends connections that nobody uses.
const IDLE: Duration = Duration::from_secs(LOG_OPEN_SECONDS);
/// Of one phone. More than it has open pages.
const MAX_SCREENS: usize = 4;
/// The daemon wants the password again.
const CLOSED: &str = "login.password";

/// What the page sends. `screen` is a secret that one open page made for itself. So another
/// page of the same phone, opened by whoever finds it, has to ask for the password.
#[derive(Deserialize)]
struct Asked {
    #[serde(flatten)]
    ask: LogAsk,
    #[serde(default)]
    screen: String,
}

type Key = (Label, String);

/// The open logs, each for one phone and one open page.
#[derive(Default)]
pub(crate) struct Logs(Mutex<HashMap<Key, Arc<Open>>>);

impl Logs {
    fn with<T>(&self, act: impl FnOnce(&mut HashMap<Key, Arc<Open>>) -> T) -> T {
        let mut open = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        open.retain(|_, one| one.is_open());
        act(&mut open)
    }

    /// Closes those that were not used for a while, and those of revoked phones.
    pub fn clean(&self) {
        self.with(|_| ());
    }

    /// Answers what only the screen of the log asks. `None` for anything else.
    pub async fn handle(
        &self,
        daemon: &Daemon,
        body: &[u8],
        paired: &Paired,
    ) -> Result<Option<Response>, WebError> {
        let Asked { ask: asked, screen } = parse(body)?;
        let is_screen = matches!(
            asked,
            LogAsk::Open { .. } | LogAsk::Close | LogAsk::Read { .. }
        );
        if !is_screen {
            return Ok(None);
        }
        if !(16..=64).contains(&screen.len()) {
            return Err(WebError::NotOffered);
        }
        let key = (paired.name.clone(), screen);
        let request = Request::Log(asked);
        match &request {
            Request::Log(LogAsk::Close) => {
                self.with(|open| open.remove(&key));
                Ok(Some(done()))
            }
            Request::Log(LogAsk::Open { .. }) => {
                let mut client = connect(daemon).await?;
                ask(&mut client, &request, PATIENCE).await?;
                let new = Arc::new(Open::new(client, paired, IDLE));
                self.with(|open| {
                    let of_phone = open.iter().filter(|((phone, _), _)| *phone == key.0);
                    let oldest = of_phone.clone().min_by_key(|(_, one)| one.last_used());
                    let oldest = oldest.map(|(key, _)| key.clone());
                    if of_phone.count() >= MAX_SCREENS
                        && let Some(oldest) = oldest
                    {
                        open.remove(&oldest);
                    }
                    open.insert(key, new);
                });
                Ok(Some(done()))
            }
            _ => {
                let found = self.with(|open| open.get(&key).cloned());
                let found = found.filter(|open| open.is_of(paired));
                let answer = match found {
                    Some(open) => open.ask(&request, PATIENCE).await,
                    // The daemon says what is missing.
                    None => ask(&mut connect(daemon).await?, &request, PATIENCE).await,
                };
                if answer
                    .as_ref()
                    .is_err_and(|error| error.failure().code == CLOSED)
                {
                    self.with(|open| open.remove(&key));
                }
                match answer? {
                    reply @ Reply::Log { .. } => json(&reply).map(Some),
                    _ => Err(unexpected()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 40_000, "{} bytes", SERVED.len());
    }
}
