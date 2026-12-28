//! Turns news from all sessions into notifications.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError},
    },
};

use murmur_client::ClientError;
use murmur_desktop::notify::{Decision, Notifier, Subject};
use murmur_proto::{Activity, EntryId, PasteState, Request, Status};

use super::{
    follow::{News, connect},
    options, show_problem,
};
use crate::settings::Settings;

/// The session that each question is from.
type Sessions = Arc<Mutex<HashMap<EntryId, String>>>;

pub(super) fn show(incoming: &mpsc::Receiver<(String, News)>, runtime: &tokio::runtime::Handle) {
    let sessions = Sessions::default();
    let (runtime, known) = (runtime.clone(), sessions.clone());
    let notifier = Notifier::new(options(), move |decision| {
        runtime.spawn(decide(decision, known.clone()));
    });
    let mut screen = Screen {
        notifier,
        sessions,
        statuses: HashMap::new(),
        paste: None,
    };
    loop {
        let next = match screen.notifier.tell_dialogs() {
            Some(wait) => incoming.recv_timeout(wait),
            None => incoming.recv().map_err(RecvTimeoutError::from),
        };
        match next {
            Ok((session, news)) => screen.take(session, news),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

struct Screen {
    notifier: Notifier,
    sessions: Sessions,
    /// The latest of each session.
    statuses: HashMap<String, Status>,
    /// When the paste began that the Human was asked about.
    paste: Option<u64>,
}

impl Screen {
    fn take(&mut self, session: String, news: News) {
        match news {
            News::Status(status) => {
                self.paste(&status);
                let open = status.approvals.iter().chain(&status.questions);
                let open = open.map(|item| item.id).collect();
                self.withdraw(&session, &open);
                self.notifier.set_dialogs(&session, Some(&status));
                self.notifier.set_roles(&session, Some(&status));
                self.statuses.insert(session, *status);
            }
            News::Left => {
                self.withdraw(&session, &HashSet::new());
                self.notifier.set_dialogs(&session, None);
                self.notifier.set_roles(&session, None);
                self.statuses.remove(&session);
            }
            News::Answer(item) => {
                self.look_at(&session);
                let _ = self.notifier.answer(&item);
            }
            News::Activity(activity) => match *activity {
                Activity::ContinuePaste => super::again(&["paste", "--continue", "--notify"]),
                activity => {
                    if let Activity::ApprovalNeeded(item) = &activity {
                        let before = lock(&self.sessions).insert(item.id, session.clone());
                        // Told again after the connection was lost.
                        if before.is_some() {
                            return;
                        }
                    }
                    self.look_at(&session);
                    self.notifier.set_cursor(Settings::load().cursor);
                    // It falls back by itself; what is left is for `murmur doctor`.
                    let _ = self.notifier.notify(&activity);
                }
            },
        }
    }

    /// Names and settings differ between sessions.
    fn look_at(&mut self, session: &str) {
        if let Some(status) = self.statuses.get(session) {
            self.notifier.set_status(status);
        }
    }

    /// Takes back the questions of a session that are not open any more.
    fn withdraw(&mut self, session: &str, open: &HashSet<EntryId>) {
        let mut answered = Vec::new();
        lock(&self.sessions).retain(|id, asked_in| {
            let is_open = asked_in != session || open.contains(id);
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
async fn decide(Decision { subject, allow }: Decision, sessions: Sessions) {
    let (session, request) = match subject {
        Subject::Message(message) => {
            let session = lock(&sessions).get(&message).cloned();
            let request = Request::Decide {
                message,
                allow,
                note: String::new(),
            };
            (session.unwrap_or_default(), request)
        }
        Subject::Paste if allow => (String::new(), Request::ContinuePaste),
        Subject::Paste => (String::new(), Request::ForgetPaste),
        // It has no buttons.
        Subject::Dialog(_) => return,
    };
    let answer = async { connect(&session).await?.request(&request).await };
    if let Err::<_, ClientError>(error) = answer.await {
        // With a PIN the notification cannot allow anything, and says so.
        tokio::task::spawn_blocking(move || show_problem(error.failure()));
    }
}
