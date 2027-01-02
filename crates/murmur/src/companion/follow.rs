//! Listens to every room of this machine, and passes on what happens there.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, mpsc},
};

use murmur_client::{Client, ClientError};
use murmur_proto::{
    Activity, Attachment, EntryId, Event, InboxItem, Item, LoginAsk, ROUTER, Reply, Request,
    ShareAsk, ShareInfo, ShareReply, SharedView, Status, Waiting,
};
use tokio::{
    sync::{Notify, oneshot},
    task::JoinHandle,
};

use super::{RETRY, windows};
use crate::hotkeys::stream;

pub(super) enum News {
    Activity(Box<Activity>),
    /// An agent answered the Human.
    Answer(Box<Item>),
    /// Another machine copied this, and the Human sees this one in a stream.
    Clip {
        title: String,
        body: String,
    },
    /// The router answered or asked back. It is in no room.
    Router(Box<Item>),
    Status(Box<Status>),
    /// What other people share with this Human there.
    Shared(Vec<ShareInfo>, Vec<SharedView>),
    /// This machine is no longer in the room.
    Left,
    /// The daemon ended.
    Lost,
    /// Another command of murmur has something to say. The answer: whether it is shown.
    Say {
        title: String,
        body: String,
        /// It has buttons that save the pasted files.
        offers_files: bool,
        /// Also if the Human chose the notifications of the system, which failed.
        anyway: bool,
        answer: oneshot::Sender<bool>,
    },
    /// The Human wants to see the places on the screen.
    Sample(oneshot::Sender<bool>),
}

/// With the ID of the room it is from, or nothing while there is none.
pub(super) type Sender = mpsc::Sender<(String, News)>;

/// Ends with the task, also if this one is dropped.
struct Follower(JoinHandle<()>);

impl Drop for Follower {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Follows the rooms there are until the daemon stops.
pub(super) async fn all(news: &Sender) -> Result<(), ClientError> {
    let socket = murmur_client::default_path();
    let mut client = Client::connect(&socket).await?;
    let mut stream = Client::connect(&socket).await?;
    stream.request(&Request::Subscribe).await?;
    let ended = Arc::new(Notify::new());
    let mut followers: HashMap<String, Follower> = HashMap::new();
    loop {
        let status = ask_status(&mut client).await?;
        let mut rooms: HashSet<String> = status.rooms.into_iter().map(|s| s.id).collect();
        if rooms.is_empty() {
            // Something can go wrong before there is one as well.
            rooms.insert(String::new());
        }
        rooms.insert(ROUTER.into());
        followers.retain(|room, follower| {
            let is_there = rooms.contains(room);
            if !is_there {
                let _ = news.send((room.clone(), News::Left));
            }
            is_there && !follower.0.is_finished()
        });
        for room in rooms {
            followers.entry(room.clone()).or_insert_with(|| {
                let (news, ended) = (news.clone(), ended.clone());
                Follower(tokio::spawn(async move {
                    // Started again if the room is still there.
                    let _ = match room == ROUTER {
                        true => router(&news).await,
                        false => one(&room, &news).await,
                    };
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

/// A connection that is about one room.
pub(super) async fn connect(room: &str) -> Result<Client, ClientError> {
    let mut client = Client::connect(&murmur_client::default_path()).await?;
    if !room.is_empty() {
        let room = room.to_owned();
        client.request(&Request::Select { room }).await?;
    }
    if let Some(key) = windows::key() {
        let ask = Request::Login(LoginAsk::Use { key });
        client.request(&ask).await?;
    }
    Ok(client)
}

async fn one(room: &str, news: &Sender) -> Result<(), ClientError> {
    let mut stream = connect(room).await?;
    let mut client = connect(room).await?;
    stream.request(&Request::Subscribe).await?;
    let send = |item| {
        let sent = news.send((room.to_owned(), item));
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
        if let Some((got, views)) = shared(&mut client).await? {
            send(News::Shared(got, views))?;
        }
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
                    let clip = items
                        .iter()
                        .filter(is_new)
                        .find_map(|item| clip_of(item, &status));
                    if let Some(news) = clip
                        && let Ok(Some(body)) = tokio::task::spawn_blocking(stream::offer).await
                    {
                        send(News::Clip { title: news, body })?;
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

/// Follows what the router says, which the Inbox has until it is read.
async fn router(news: &Sender) -> Result<(), ClientError> {
    let mut stream = connect("").await?;
    let mut client = connect("").await?;
    stream.request(&Request::Subscribe).await?;
    // What waits already is no news.
    let mut known: HashSet<_> = of_router(&mut client).await?.iter().map(id).collect();
    loop {
        let Reply::Activity(Activity::HistoryChanged) = stream.next().await? else {
            continue;
        };
        for item in of_router(&mut client).await? {
            if known.insert(item.id) {
                let sent = news.send((String::new(), News::Router(Box::new(item))));
                sent.map_err(|_| ClientError::Disconnected)?;
            }
        }
    }
}

/// What another machine of this Human copied, without the text itself.
fn clip_of(item: &Item, status: &Status) -> Option<String> {
    let mut machines = status.machines.iter();
    let is_here = machines.any(|one| one.is_this && one.name == item.machine);
    if is_here || item.other_human.is_some() {
        return None;
    }
    let what = match &item.event {
        Event::ClipText(_) => "text".to_owned(),
        Event::ClipFiles(files) => match files.as_slice() {
            [] => return None,
            [one] if !one.is_text() => one.name.clone(),
            files => Attachment::counted(files),
        },
        _ => return None,
    };
    Some(format!("New from {}: {what}", item.machine))
}

fn id(item: &Item) -> EntryId {
    item.id
}

async fn of_router(client: &mut Client) -> Result<Vec<Item>, ClientError> {
    match client.request(&Request::Inbox).await {
        Ok(Reply::Inbox { items, .. }) => {
            let items = items.into_iter().filter(InboxItem::is_of_router);
            let item = |entry: InboxItem| match entry.what {
                Waiting::Answer { item } => Some(item),
                _ => None,
            };
            Ok(items.filter_map(item).collect())
        }
        // This machine is in no room yet.
        Err(ClientError::Refused(_)) => Ok(Vec::new()),
        Ok(_) => Err(ClientError::Malformed),
        Err(error) => Err(error),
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
        // This machine is in no room yet.
        Err(ClientError::Refused(_)) => Ok(Vec::new()),
        Ok(_) => Err(ClientError::Malformed),
        Err(error) => Err(error),
    }
}

async fn shared(
    client: &mut Client,
) -> Result<Option<(Vec<ShareInfo>, Vec<SharedView>)>, ClientError> {
    match client.request(&Request::Share(ShareAsk::Show)).await {
        Ok(Reply::Share(ShareReply::State { got, views, .. })) => Ok(Some((got, views))),
        // This machine is in no room yet, or the page of it needs a login first.
        Err(ClientError::Refused(_)) => Ok(None),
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
