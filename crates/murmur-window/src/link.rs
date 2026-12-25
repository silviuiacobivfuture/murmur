//! The connection to the daemon. It runs on its own thread, so the window never
//! waits for it, and it wakes the window only when there is something to show.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    time::Duration,
};

use eframe::egui;
use murmur_client::ClientError;
use murmur_core::Timestamp;
use murmur_proto::{Activity, Failure, Item, Reply, Request, Status, Transfer};
use tokio::{
    sync::{Notify, mpsc},
    task::JoinSet,
    time::sleep,
};

use crate::{
    WindowError,
    control::{Control, connect, send},
    text,
};

/// Items asked for at a time.
pub const PAGE: u16 = 200;

const FIRST_RETRY: Duration = Duration::from_millis(250);
const LAST_RETRY: Duration = Duration::from_secs(3);
/// Activity often comes in bursts. Waiting briefly turns a burst into one update.
const SETTLE: Duration = Duration::from_millis(40);
/// Progress changes constantly, but is readable at a few updates a second.
const PROGRESS: Duration = Duration::from_millis(125);
const WAITING_UPDATES: usize = 256;
const WAITING_COMMANDS: usize = 64;

pub enum Update {
    Offline(Failure),
    /// Also means that the daemon is connected.
    Status(Arc<Status>),
    /// `before` is `None` for the newest page.
    History {
        before: Option<Timestamp>,
        items: Vec<Item>,
    },
    HistoryFailed(Failure),
    Moved(Transfer),
    Problem(Failure),
    /// Whether the Human's own actions work without asking for the PIN.
    Unlocked(bool),
    Answer {
        id: u64,
        result: Box<Result<Reply, Failure>>,
    },
}

enum Command {
    Ask { id: u64, request: Box<Request> },
    History { before: Timestamp },
    Lock,
}

/// The window's end of the connection. Dropping it stops the thread.
pub struct Link {
    commands: mpsc::Sender<Command>,
    updates: Receiver<Update>,
    retry: Arc<Notify>,
    touched: Arc<AtomicU64>,
    next: u64,
}

impl Link {
    pub fn start(socket: PathBuf, wake: egui::Context) -> Result<Self, WindowError> {
        let background = |error: std::io::Error| WindowError::Background(error.to_string());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(background)?;
        let (commands, receiver) = mpsc::channel(WAITING_COMMANDS);
        let (sender, updates) = sync_channel(WAITING_UPDATES);
        let retry = Arc::new(Notify::new());
        let touched = Arc::new(AtomicU64::new(text::now()));
        let worker = Worker {
            control: Arc::new(Control::new(socket.clone(), touched.clone())),
            socket,
            out: Out { sender, wake },
            retry: retry.clone(),
        };
        std::thread::Builder::new()
            .name("murmur-link".into())
            .spawn(move || runtime.block_on(worker.run(receiver)))
            .map_err(background)?;
        Ok(Self {
            commands,
            updates,
            retry,
            touched,
            next: 0,
        })
    }

    /// Sends a request. The answer arrives as `Update::Answer` with the
    /// returned number, or `None` if too many requests are waiting.
    pub fn ask(&mut self, request: Request) -> Option<u64> {
        self.next += 1;
        let id = self.next;
        self.commands
            .try_send(Command::Ask {
                id,
                request: Box::new(request),
            })
            .ok()
            .map(|()| id)
    }

    /// Asks for the page of history before a time.
    pub fn older(&self, before: Timestamp) -> bool {
        self.commands.try_send(Command::History { before }).is_ok()
    }

    /// Tries to connect now instead of waiting for the next attempt.
    pub fn retry(&self) {
        self.retry.notify_one();
    }

    /// Notes that the Human is here. Returns how long it has been, in milliseconds.
    pub fn touch(&self) -> u64 {
        let now = text::now();
        now.saturating_sub(self.touched.swap(now, Ordering::Relaxed))
    }

    /// Pretends that the last input was longer ago.
    #[cfg(test)]
    pub fn rewind(&self, millis: u64) {
        self.touched.store(text::now() - millis, Ordering::Relaxed);
    }

    /// Makes the Human's own actions need the PIN again.
    pub fn lock(&self) -> bool {
        self.commands.try_send(Command::Lock).is_ok()
    }

    pub fn next(&self) -> Option<Update> {
        self.updates.try_recv().ok()
    }
}

#[derive(Clone)]
struct Out {
    sender: SyncSender<Update>,
    wake: egui::Context,
}

/// The window has closed.
struct Closed;

impl Out {
    fn send(&self, update: Update) -> Result<(), Closed> {
        let delay = match update {
            Update::Moved(_) => PROGRESS,
            _ => Duration::ZERO,
        };
        self.sender.send(update).map_err(|_| Closed)?;
        self.wake.request_repaint_after(delay);
        Ok(())
    }
}

/// Why a connection ended.
enum End {
    Closed,
    Lost(ClientError),
}

impl From<Closed> for End {
    fn from(_: Closed) -> Self {
        Self::Closed
    }
}

impl From<ClientError> for End {
    fn from(error: ClientError) -> Self {
        Self::Lost(error)
    }
}

struct Worker {
    socket: PathBuf,
    out: Out,
    retry: Arc<Notify>,
    control: Arc<Control>,
}

impl Worker {
    async fn run(self, mut commands: mpsc::Receiver<Command>) {
        let mut running = JoinSet::new();
        let watch = self.watch();
        tokio::pin!(watch);
        loop {
            tokio::select! {
                () = &mut watch => return,
                command = commands.recv() => match command {
                    Some(command) => {
                        let control = self.control.clone();
                        running.spawn(answer(self.socket.clone(), self.out.clone(), control, command));
                    }
                    None => return,
                },
                Some(_) = running.join_next() => {}
                () = self.control.idle() => {
                    if self.out.send(Update::Unlocked(false)).is_err() {
                        return;
                    }
                }
            }
        }
    }

    /// Follows the daemon, reconnecting whenever it goes away.
    async fn watch(&self) {
        let mut delay = FIRST_RETRY;
        let mut shown = None;
        loop {
            let mut connected = false;
            let error = match self.follow(&mut connected).await {
                End::Closed => return,
                End::Lost(error) => error,
            };
            if self.control.lost() && self.out.send(Update::Unlocked(false)).is_err() {
                return;
            }
            if connected {
                delay = FIRST_RETRY;
                shown = None;
            }
            // Repeating the same error would only repaint the same window.
            if shown.as_ref() != Some(&error) {
                if self.out.send(Update::Offline(error.failure())).is_err() {
                    return;
                }
                shown = Some(error);
            }
            tokio::select! {
                () = sleep(delay) => delay = (delay * 2).min(LAST_RETRY),
                () = self.retry.notified() => delay = FIRST_RETRY,
            }
        }
    }

    async fn follow(&self, connected: &mut bool) -> End {
        match self.follow_until_lost(connected).await {
            Ok(never) => match never {},
            Err(end) => end,
        }
    }

    async fn follow_until_lost(
        &self,
        connected: &mut bool,
    ) -> Result<std::convert::Infallible, End> {
        let mut client = connect(&self.socket).await?;
        let (sender, mut activity) = mpsc::channel(WAITING_COMMANDS);
        // A separate task, because a read must not be interrupted halfway.
        let mut reader = JoinSet::new();
        reader.spawn(async move {
            let mut reply = client.request(&Request::Subscribe).await;
            loop {
                let ended = reply.is_err();
                if sender.send(reply).await.is_err() || ended {
                    return;
                }
                reply = client.next().await;
            }
        });

        let mut last = None;
        let mut stale = Stale {
            status: true,
            history: true,
        };
        loop {
            if std::mem::take(&mut stale.status) {
                let status = self.status().await?;
                if last.as_ref() != Some(&status) {
                    last = Some(status.clone());
                    self.out.send(Update::Status(status))?;
                }
                *connected = true;
            }
            if std::mem::take(&mut stale.history) {
                let items = history(&self.socket, None).await?;
                self.out.send(Update::History {
                    before: None,
                    items,
                })?;
            }
            let reply = activity.recv().await.ok_or(ClientError::Disconnected)?;
            self.note(reply?, &mut stale)?;
            if stale.status || stale.history {
                sleep(SETTLE).await;
            }
            while let Ok(reply) = activity.try_recv() {
                self.note(reply?, &mut stale)?;
            }
        }
    }

    async fn status(&self) -> Result<Arc<Status>, ClientError> {
        match send(&self.socket, &Request::Status).await? {
            Reply::Status(status) => Ok(Arc::new(status)),
            _ => Err(ClientError::Malformed),
        }
    }

    fn note(&self, reply: Reply, stale: &mut Stale) -> Result<(), Closed> {
        let Reply::Activity(activity) = reply else {
            return Ok(());
        };
        match activity {
            Activity::StatusChanged | Activity::ApprovalNeeded(_) => stale.status = true,
            Activity::HistoryChanged => stale.history = true,
            Activity::Moved(transfer) => self.out.send(Update::Moved(transfer))?,
            Activity::Problem(failure) => self.out.send(Update::Problem(failure))?,
        }
        Ok(())
    }
}

/// What has to be loaded again.
struct Stale {
    status: bool,
    history: bool,
}

async fn answer(socket: PathBuf, out: Out, control: Arc<Control>, command: Command) {
    let update = match command {
        Command::Ask { id, request } => {
            let (result, unlocked) = control.ask(&request).await;
            if let Some(unlocked) = unlocked
                && out.send(Update::Unlocked(unlocked)).is_err()
            {
                return;
            }
            let result = result.map_err(|error| error.failure());
            Update::Answer {
                id,
                result: Box::new(result),
            }
        }
        Command::History { before } => match history(&socket, Some(before)).await {
            Ok(items) => Update::History {
                before: Some(before),
                items,
            },
            Err(error) => Update::HistoryFailed(error.failure()),
        },
        Command::Lock => {
            control.lock().await;
            Update::Unlocked(false)
        }
    };
    // Fails only when the window has closed, and then nobody needs the answer.
    let _ = out.send(update);
}

async fn history(socket: &Path, before: Option<Timestamp>) -> Result<Vec<Item>, ClientError> {
    let ask = Request::History {
        before,
        limit: PAGE,
    };
    match send(socket, &ask).await? {
        Reply::Items { items } => Ok(items),
        _ => Err(ClientError::Malformed),
    }
}
