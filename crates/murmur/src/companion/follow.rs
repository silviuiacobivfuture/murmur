//! Listens to every session of this machine, and passes on what happens there.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, mpsc},
};

use murmur_client::{Client, ClientError};
use murmur_proto::{Activity, Event, Item, Reply, Request, Status};
use tokio::{sync::Notify, task::JoinHandle};

use super::RETRY;

pub(super) enum News {
    Activity(Box<Activity>),
    /// An agent answered the Human.
    Answer(Box<Item>),
    Status(Box<Status>),
    /// This machine is no longer in the session.
    Left,
}

/// With the ID of the session it is from, or nothing while there is none.
pub(super) type Sender = mpsc::Sender<(String, News)>;

/// Ends with the task, also if this one is dropped.
struct Follower(JoinHandle<()>);

impl Drop for Follower {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Follows the sessions there are until the daemon stops.
pub(super) async fn all(news: &Sender) -> Result<(), ClientError> {
    let socket = murmur_client::default_path();
    let mut client = Client::connect(&socket).await?;
    let mut stream = Client::connect(&socket).await?;
    stream.request(&Request::Subscribe).await?;
    let ended = Arc::new(Notify::new());
    let mut followers: HashMap<String, Follower> = HashMap::new();
    loop {
        let status = ask_status(&mut client).await?;
        let mut sessions: HashSet<String> = status.sessions.into_iter().map(|s| s.id).collect();
        if sessions.is_empty() {
            // Something can go wrong before there is one as well.
            sessions.insert(String::new());
        }
        followers.retain(|session, follower| {
            let is_there = sessions.contains(session);
            if !is_there {
                let _ = news.send((session.clone(), News::Left));
            }
            is_there && !follower.0.is_finished()
        });
        for session in sessions {
            followers.entry(session.clone()).or_insert_with(|| {
                let (news, ended) = (news.clone(), ended.clone());
                Follower(tokio::spawn(async move {
                    // Started again if the session is still there.
                    let _ = one(&session, &news).await;
                    ended.notify_one();
                }))
            });
        }
        // Several things often change at once.
        tokio::time::sleep(RETRY).await;
        tokio::select! {
            changed = status_changed(&mut stream) => changed?,
            () = ended.notified() => {}
        }
    }
}

async fn status_changed(stream: &mut Client) -> Result<(), ClientError> {
    while !matches!(
        stream.next().await?,
        Reply::Activity(Activity::StatusChanged)
    ) {}
    Ok(())
}

/// A connection that is about one session.
pub(super) async fn connect(session: &str) -> Result<Client, ClientError> {
    let mut client = Client::connect(&murmur_client::default_path()).await?;
    if !session.is_empty() {
        let session = session.to_owned();
        client.request(&Request::Select { session }).await?;
    }
    Ok(client)
}

async fn one(session: &str, news: &Sender) -> Result<(), ClientError> {
    let mut stream = connect(session).await?;
    let mut client = connect(session).await?;
    stream.request(&Request::Subscribe).await?;
    let send = |item| {
        let sent = news.send((session.to_owned(), item));
        sent.map_err(|_| ClientError::Disconnected)
    };
    // Approvals that arrived while nothing was listening still need an answer.
    let mut known = HashSet::new();
    let mut told = newest(&mut client)
        .await?
        .first()
        .map(|item| item.timestamp);
    let mut status = ask_status(&mut client).await?;
    loop {
        // First, since it says how to notify.
        send(News::Status(Box::new(status.clone())))?;
        for item in status.approvals.iter().chain(&status.questions) {
            if known.insert(item.id) {
                send(News::Activity(Box::new(Activity::ApprovalNeeded(
                    item.clone(),
                ))))?;
            }
        }
        status = loop {
            match stream.next().await? {
                Reply::Activity(Activity::StatusChanged) => break ask_status(&mut client).await?,
                Reply::Activity(Activity::HistoryChanged) => {
                    let items = newest(&mut client).await?;
                    let is_new = |item: &&Item| Some(item.timestamp) > told;
                    for item in items.iter().filter(is_new).rev() {
                        if matches!(item.event, Event::Answer(_)) {
                            send(News::Answer(Box::new(item.clone())))?;
                        }
                    }
                    told = told.max(items.first().map(|item| item.timestamp));
                }
                Reply::Activity(Activity::ApprovalNeeded(item)) => {
                    if known.insert(item.id) {
                        send(News::Activity(Box::new(Activity::ApprovalNeeded(item))))?;
                    }
                }
                Reply::Activity(activity) => send(News::Activity(Box::new(activity)))?,
                _ => return Err(ClientError::Malformed),
            }
        };
    }
}

/// The last entries of the history, newest first.
async fn newest(client: &mut Client) -> Result<Vec<Item>, ClientError> {
    let request = Request::History {
        before: None,
        limit: 20,
        with: None,
    };
    match client.request(&request).await {
        Ok(Reply::Items { items }) => Ok(items),
        // This machine is in no session yet.
        Err(ClientError::Refused(_)) => Ok(Vec::new()),
        Ok(_) => Err(ClientError::Malformed),
        Err(error) => Err(error),
    }
}

pub(super) async fn ask_status(client: &mut Client) -> Result<Status, ClientError> {
    match client.request(&Request::Status).await? {
        Reply::Status(status) => Ok(status),
        _ => Err(ClientError::Malformed),
    }
}
