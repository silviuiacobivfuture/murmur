//! `murmur watch`: a live screen on a terminal, lines or JSON anywhere else.

use murmur_client::Client;
use murmur_proto::{Activity, Reply, Request};
use tokio::sync::mpsc;

use super::{
    Outcome, live,
    messages::Names,
    watch_log::{Seen, activity},
};
use crate::{CliError, Env, daemon::Daemon, error::exit};

pub const RECENT: u16 = 30;
const BUFFER: usize = 256;

pub type News = Result<Activity, CliError>;

pub async fn run(env: &mut Env) -> Outcome {
    // Fail at once when nothing is running, rather than showing an empty view.
    let mut daemon = Daemon::connect(env).await?;
    if env.json || env.width.is_none() || !env.can_ask() || !env.can_draw {
        return lines(env, &mut daemon).await;
    }
    live::run(env, &mut daemon).await
}

/// Sends what happens to a channel. Reading runs in its own task because it
/// must not be cancelled in the middle of a line.
pub async fn subscribe(env: &Env) -> Result<mpsc::Receiver<News>, CliError> {
    let mut client = Client::connect(&env.socket).await?;
    if let Some(session) = env.session.clone() {
        client.request(&Request::Select { session }).await?;
    }
    let (sender, receiver) = mpsc::channel(BUFFER);
    tokio::spawn(async move {
        let mut reply = client.request(&Request::Subscribe).await;
        loop {
            let news = match reply {
                Ok(Reply::Activity(activity)) => Ok(activity),
                // A daemon may confirm the subscription first.
                Ok(_) => Ok(Activity::StatusChanged),
                Err(error) => Err(CliError::Client(error)),
            };
            let ended = news.is_err();
            if sender.send(news).await.is_err() || ended {
                return;
            }
            reply = client.next().await;
        }
    });
    Ok(receiver)
}

async fn lines(env: &mut Env, daemon: &mut Daemon) -> Outcome {
    let mut news = subscribe(env).await?;
    let mut seen = Seen::default();
    if !env.json {
        seen.status(&env.look(), &daemon.status().await?);
        let items = daemon.history(None, RECENT).await?;
        let names = Names::new(&daemon.status().await?, &items);
        seen.history(&env.look(), &names, &items);
        env.note("Following the session. Press Ctrl+C to stop.");
    }
    while let Some(event) = news.recv().await {
        let event = event?;
        if env.json {
            // One object per line, whatever the output is.
            let line = crate::json::render(&Reply::Activity(event), false)?;
            env.print(&line)?;
            continue;
        }
        let look = env.look();
        let new = match &event {
            Activity::StatusChanged => seen.status(&look, &daemon.status().await?),
            Activity::HistoryChanged => {
                let items = daemon.history(None, RECENT).await?;
                let names = Names::new(&daemon.status().await?, &items);
                seen.history(&look, &names, &items)
            }
            other => activity(&look, other).into_iter().collect(),
        };
        for line in new {
            env.print(&line)?;
        }
    }
    Ok(exit::OK)
}
