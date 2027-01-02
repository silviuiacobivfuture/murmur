//! Turns news from all rooms into notifications.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use murmur_client::ClientError;
use murmur_desktop::notify::{Decision, Notifier, Subject};
use murmur_proto::{
    Activity, EntryId, LogAsk, PasteState, Request, Status, TransferAsk, WarningKind,
};

use super::{
    follow::{News, connect},
    options, show_problem,
};
use crate::settings::Settings;

/// How often to try whether the system can show notifications again.
const LOOK_AGAIN: Duration = Duration::from_secs(30);

/// The room that each question is from.
type Rooms = Arc<Mutex<HashMap<EntryId, String>>>;

pub(super) fn show(incoming: &mpsc::Receiver<(String, News)>, runtime: &tokio::runtime::Handle) {
    let rooms = Rooms::default();
    let (deciding, known) = (runtime.clone(), rooms.clone());
    let cards = crate::cards::options(Settings::load().screen, runtime.clone());
    let notifier = Notifier::new(options(Some(cards)), move |decision| {
        deciding.spawn(decide(decision, known.clone()));
    });
    let mut screen = Screen {
        notifier,
        rooms,
        statuses: HashMap::new(),
        paste: None,
        looked: None,
    };
    loop {
        let next = match screen.notifier.tell_dialogs() {
            Some(wait) => incoming.recv_timeout(wait),
            None => incoming.recv().map_err(RecvTimeoutError::from),
        };
        match next {
            Ok((room, news)) => {
                screen.take(room, news);
                if screen.can_show_again() {
                    runtime.spawn(log(LogAsk::CanShow));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if let Some(failure) = screen.notifier.take_missed() {
            runtime.spawn(log(LogAsk::NotShown { failure }));
        }
    }
}

/// The log of murmur says why a pop-up did not come.
async fn log(ask: LogAsk) {
    if let Ok(mut client) = connect("").await {
        let _ = client.request(&Request::Log(ask)).await;
    }
}

struct Screen {
    notifier: Notifier,
    rooms: Rooms,
    /// The latest of each room.
    statuses: HashMap<String, Status>,
    /// When the paste began that the Human was asked about.
    paste: Option<u64>,
    /// When it was last tried whether the system can show notifications again.
    looked: Option<Instant>,
}

impl Screen {
    fn take(&mut self, room: String, news: News) {
        match news {
            News::Status(status) => {
                self.paste(&status);
                let open = status.approvals.iter().chain(&status.questions);
                let open = open.map(|item| item.id).collect();
                self.withdraw(&room, &open);
                self.notifier.set_dialogs(&room, Some(&status));
                self.notifier.set_roles(&room, Some(&status));
                self.notifier.set_people(&room, Some(&status));
                self.notifier.set_limits(&room, Some(&status));
                self.statuses.insert(room, *status);
            }
            News::Shared(got, views) => {
                self.look_at(&room);
                self.notifier.set_shared(&room, &got, &views);
            }
            News::Left => {
                self.notifier.forget_shared(&room);
                self.withdraw(&room, &HashSet::new());
                self.notifier.set_dialogs(&room, None);
                self.notifier.set_roles(&room, None);
                self.notifier.set_people(&room, None);
                self.notifier.set_limits(&room, None);
                self.statuses.remove(&room);
            }
            News::Lost => self.notifier.lost(),
            News::Say {
                title,
                body,
                offers_files,
                anyway,
                answer,
            } => {
                let is_shown = match offers_files {
                    true => self.offer_files(&title, &body),
                    false => {
                        self.look_at(&room);
                        self.notifier.show_for(&title, &body, anyway)
                    }
                };
                let _ = answer.send(is_shown);
            }
            News::Sample(answer) => {
                self.look_at(&room);
                let _ = answer.send(self.notifier.sample().is_ok());
            }
            News::Answer(item) => {
                self.look_at(&room);
                let _ = self.notifier.answer(&item);
            }
            News::Clip { title, body } => {
                self.look_at(&room);
                self.notifier.show_for(&title, &body, false);
            }
            News::Router(item) => {
                // It is in no room, so any of them says how to notify.
                let room = self.statuses.keys().next().cloned();
                self.look_at(&room.unwrap_or_default());
                let _ = self.notifier.router(&item);
            }
            News::Activity(activity) => match *activity {
                Activity::ContinuePaste => super::again(&["paste", "--continue", "--notify"]),
                Activity::OpenSsh { machine } => super::ssh_window::open(&room, &machine),
                activity => {
                    if let Activity::ApprovalNeeded(item) = &activity {
                        let before = lock(&self.rooms).insert(item.id, room.clone());
                        // Told again after the connection was lost.
                        if before.is_some() {
                            return;
                        }
                    }
                    self.look_at(&room);
                    self.notifier.in_room(&room);
                    self.notifier.set_cursor(Settings::load().cursor);
                    // It falls back by itself; what is left is for `murmur doctor`.
                    let _ = self.notifier.notify(&activity);
                }
            },
        }
    }

    /// Whether this machine warns that it can show no notices, and now it can.
    fn can_show_again(&mut self) -> bool {
        let this = |status: &Status| {
            let this = status.machines.iter().find(|one| one.is_this);
            let warnings = this
                .and_then(|one| one.facts.as_ref())
                .map(|it| &it.warnings);
            let mut all = warnings.into_iter().flatten();
            all.any(|one| one.kind == WarningKind::NoNotices)
        };
        let is_recent = self.looked.is_some_and(|at| at.elapsed() < LOOK_AGAIN);
        if is_recent || !self.statuses.values().any(this) {
            return false;
        }
        self.looked = Some(Instant::now());
        self.notifier.check_system().is_ok()
    }

    /// Whatever shows the boxes, since only this process stays to hear the answer.
    fn offer_files(&mut self, title: &str, body: &str) -> bool {
        // It is of no room, so any of them says how to notify.
        let room = self.statuses.keys().next().cloned();
        self.look_at(&room.unwrap_or_default());
        self.notifier.answered(Subject::Files);
        self.notifier.offer_files(title, body).is_ok()
    }

    /// Names and settings differ between rooms.
    fn look_at(&mut self, room: &str) {
        self.notifier.set_screen(Settings::load().screen);
        if let Some(status) = self.statuses.get(room) {
            self.notifier.set_status(status);
        }
    }

    /// Takes back the questions of a room that are not open any more.
    fn withdraw(&mut self, room: &str, open: &HashSet<EntryId>) {
        let mut answered = Vec::new();
        lock(&self.rooms).retain(|id, asked_in| {
            let is_open = asked_in != room || open.contains(id);
            if !is_open {
                answered.push(*id);
            }
            is_open
        });
        for id in answered {
            self.notifier.answered(Subject::Message(id));
        }
    }

    /// Asks once about each interrupted paste, as soon as it can continue.
    fn paste(&mut self, status: &Status) {
        let ready = status.paste.as_ref();
        let ready = ready.filter(|paste| paste.state == PasteState::Ready);
        if let Some(paste) = ready.filter(|paste| self.paste != Some(paste.started)) {
            self.paste = Some(paste.started);
            self.notifier.set_screen(Settings::load().screen);
            self.notifier.set_status(status);
            let _ = self.notifier.paste(paste);
        } else if ready.is_none() && self.paste.is_some() {
            self.notifier.answered(Subject::Paste);
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Carries out the answer given in a notification.
async fn decide(Decision { subject, allow }: Decision, rooms: Rooms) {
    let (room, request) = match subject {
        Subject::Message(message) => {
            let room = lock(&rooms).get(&message).cloned();
            let request = Request::Decide {
                message,
                allow,
                note: String::new(),
            };
            (room.unwrap_or_default(), request)
        }
        Subject::Paste if allow => (String::new(), Request::ContinuePaste),
        Subject::Paste => (String::new(), Request::ForgetPaste),
        Subject::Files if allow => return super::again(&["paste", "--save", "--notify"]),
        Subject::Files => return super::again(&["paste", "--save", "--show", "--notify"]),
        // It has no buttons.
        Subject::Dialog(_) => return,
    };
    ask(&room, &request).await;
}

/// Carries out what the Human pressed on a notification or a card, and tells if it fails.
pub(crate) async fn ask(room: &str, request: &Request) {
    let answer = async { connect(room).await?.request(request).await };
    if let Err::<_, ClientError>(error) = answer.await {
        let failure = error.failure();
        let stops = matches!(request, Request::Transfers(TransferAsk::Cancel { .. }));
        if stops && failure.code != "login.needed" {
            // It had ended before the press arrived.
            return;
        }
        if failure.code == "login.needed" {
            // The window asks for the password, and then this one is logged in too.
            super::again(&["ui", "--notify"]);
        }
        // With a PIN the notification cannot allow anything, and says so.
        tokio::task::spawn_blocking(move || show_problem(failure));
    }
}
