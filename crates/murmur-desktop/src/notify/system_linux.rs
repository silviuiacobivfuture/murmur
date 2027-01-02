//! System notifications through the freedesktop D-Bus service, such as dunst.

use std::{
    collections::HashMap,
    future::poll_fn,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use murmur_core::Popups;
use zbus::{
    Proxy, Variant, block_on, connection,
    export::futures_core::Stream,
    proxy::{MethodFlags, SignalStream},
};

use super::{Decide, Decision, Notice, OpenWindow, Subject, SystemChannel};
use crate::DesktopError;

/// How long a question is shown, in milliseconds.
const QUESTION: i32 = 15_000;
/// How long progress is shown without news, in milliseconds.
const PROGRESS: i32 = 10_000;
const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const PATIENCE: Duration = Duration::from_secs(2);

impl From<zbus::Error> for DesktopError {
    fn from(error: zbus::Error) -> Self {
        Self::Notifications(error.to_string())
    }
}

/// Our notifications on screen, by the service's number for them, with the
/// question that each asks.
type Open = Arc<Mutex<HashMap<u32, Option<Subject>>>>;

fn lock(open: &Open) -> MutexGuard<'_, HashMap<u32, Option<Subject>>> {
    open.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Link {
    service: Proxy<'static>,
    /// The service reads the body as HTML-like markup.
    markup: bool,
    actions: bool,
    /// It has no buttons. Several actions open a menu that takes the keyboard,
    /// but `default` runs directly.
    is_dunst: bool,
}

pub(super) struct System {
    link: Option<Link>,
    open: Open,
    decide: Decide,
    window: Option<OpenWindow>,
    /// The one that says how far the files are.
    progress: Option<u32>,
}

impl System {
    pub fn new(decide: Decide, window: Option<OpenWindow>) -> Self {
        Self {
            link: None,
            open: Open::default(),
            decide,
            window,
            progress: None,
        }
    }

    /// `start` allows D-Bus to start the service if it is not running.
    fn link(&mut self, start: bool) -> Result<&Link, DesktopError> {
        if self
            .link
            .as_ref()
            .is_some_and(|link| link.service.connection().is_closed())
        {
            self.link = None;
        }
        if self.link.is_none() {
            // Numbers of an earlier connection mean nothing to this one.
            lock(&self.open).clear();
            self.link = Some(self.connect(start)?);
        }
        self.link
            .as_ref()
            .ok_or_else(|| DesktopError::Notifications("the connection was lost".into()))
    }

    fn connect(&self, start: bool) -> Result<Link, DesktopError> {
        let (service, capabilities, server, signals) = block_on(async {
            let connection = connection::Builder::session()
                .method_timeout(PATIENCE)
                .build()
                .await?;
            let service = Proxy::new_owned(connection, SERVICE, PATH, SERVICE).await?;
            let flags = if start {
                MethodFlags::empty()
            } else {
                MethodFlags::NO_AUTO_START
            };
            let capabilities: Option<Vec<String>> = service
                .call_with_flags("GetCapabilities", flags, &())
                .await?;
            // Its name, maker, version and protocol. Not every service says.
            let server: zbus::Result<(String, String, String, String)> =
                service.call("GetServerInformation", &()).await;
            let server = server.map(|(name, ..)| name).unwrap_or_default();
            let signals = service.receive_all_signals().await?;
            zbus::Result::Ok((service, capabilities.unwrap_or_default(), server, signals))
        })?;
        let (open, decide) = (self.open.clone(), self.decide.clone());
        let window = self.window.clone();
        thread::Builder::new()
            .name("notifications".into())
            .spawn(move || listen(signals, &open, &decide, window.as_ref()))
            .map_err(|error| DesktopError::Notifications(error.to_string()))?;
        let has = |name: &str| capabilities.iter().any(|capability| capability == name);
        Ok(Link {
            service,
            markup: has("body-markup"),
            actions: has("actions"),
            is_dunst: server == "dunst",
        })
    }

    fn send(&mut self, notice: &Notice, popups: Popups) -> Result<u32, DesktopError> {
        let has_window = self.window.is_some();
        let link = self.link(true)?;
        let body = if link.markup {
            escape(&notice.body)
        } else {
            notice.body.clone()
        };
        let buttons = notice.approval.filter(|_| popups == Popups::Buttons);
        let buttons = buttons.and_then(Subject::labels);
        let mut actions = Vec::new();
        // dunst runs this one at once if there are others, so they need a menu.
        if has_window && !(buttons.is_some() && link.is_dunst) {
            actions.extend(["default", "Open murmur"]);
        }
        if let Some((yes, no)) = buttons {
            actions.extend(["allow", yes, "deny", no]);
        }
        if !link.actions {
            actions.clear();
        }
        // Long enough to answer, but it must not cover the screen until then:
        // the question also waits in the window and in the status bar.
        let timeout = if notice.asks { QUESTION } else { -1 };
        let hints = HashMap::from([
            ("urgency", Variant::from(1u8)),
            ("desktop-entry", Variant::from("murmur")),
        ]);
        let message = (
            "murmur",
            0u32,
            "",
            notice.title.as_str(),
            body.as_str(),
            actions,
            hints,
            timeout,
        );
        Ok(block_on(link.service.call("Notify", &message))?)
    }

    fn say_progress(&mut self, title: &str, detail: &str) -> Result<u32, DesktopError> {
        let before = self.progress.unwrap_or(0);
        let link = self.link(true)?;
        let body = match link.markup {
            true => escape(detail),
            false => detail.to_owned(),
        };
        let hints = HashMap::from([
            ("urgency", Variant::from(0u8)),
            ("desktop-entry", Variant::from("murmur")),
            // It is worth nothing later, so no list keeps it.
            ("transient", Variant::from(true)),
        ]);
        let none: Vec<&str> = Vec::new();
        let message = (
            "murmur",
            before,
            "",
            title,
            body.as_str(),
            none,
            hints,
            PROGRESS,
        );
        Ok(block_on(link.service.call("Notify", &message))?)
    }
}

impl SystemChannel for System {
    fn send(&mut self, notice: &Notice, popups: Popups) -> Result<(), DesktopError> {
        let number = match System::send(self, notice, popups) {
            Ok(number) => number,
            Err(_) => {
                // The service may have restarted since the last time.
                self.link = None;
                System::send(self, notice, popups)?
            }
        };
        lock(&self.open).insert(number, notice.approval);
        Ok(())
    }

    fn progress(&mut self, words: Option<(&str, &str)>) {
        self.progress = match words {
            // Without it, the files still arrive.
            Some((title, detail)) => self.say_progress(title, detail).ok(),
            None => {
                if let (Some(number), Some(link)) = (self.progress, &self.link) {
                    let _: zbus::Result<()> =
                        block_on(link.service.call("CloseNotification", &(number,)));
                }
                None
            }
        };
    }

    fn close(&mut self, subject: Subject) {
        let numbers: Vec<u32> = {
            let mut open = lock(&self.open);
            let numbers = open
                .iter()
                .filter(|(_, shown)| **shown == Some(subject))
                .map(|(number, _)| *number)
                .collect();
            open.retain(|_, shown| *shown != Some(subject));
            numbers
        };
        if let Some(link) = &self.link {
            for number in numbers {
                // It may be gone already, which is just as good.
                let _: zbus::Result<()> =
                    block_on(link.service.call("CloseNotification", &(number,)));
            }
        }
    }

    fn check(&mut self) -> Result<(), DesktopError> {
        self.link = None;
        self.link(true).map(|_| ())
    }

    /// Asks dunst and KDE, without starting them. Others have no such question.
    fn is_paused(&mut self) -> bool {
        let Ok(link) = self.link(false) else {
            return false;
        };
        let ask = async |what: (&str, &str)| {
            let connection = link.service.connection().clone();
            let properties = "org.freedesktop.DBus.Properties";
            let service = Proxy::new_owned(connection, SERVICE, PATH, properties).await?;
            service
                .call_with_flags::<_, _, zbus::OwnedVariant>(
                    "Get",
                    MethodFlags::NO_AUTO_START,
                    &what,
                )
                .await
        };
        // KDE keeps quiet by itself, but it cannot do so for cards of murmur.
        let all = [("org.dunstproject.cmd0", "paused"), (SERVICE, "Inhibited")];
        all.into_iter().any(|what| match block_on(ask(what)) {
            Ok(Some(value)) => bool::try_from(value).unwrap_or(false),
            _ => false,
        })
    }
}

/// Waits for answers until the connection closes.
fn listen(
    mut signals: SignalStream<'static>,
    open: &Open,
    decide: &Decide,
    window: Option<&OpenWindow>,
) {
    block_on(async {
        while let Some(signal) = poll_fn(|cx| Pin::new(&mut signals).poll_next(cx)).await {
            let header = signal.header();
            let Some(member) = header.member() else {
                continue;
            };
            match member.as_str() {
                "ActionInvoked" => {
                    let Ok((number, action)) = signal.body().deserialize::<(u32, String)>() else {
                        continue;
                    };
                    let allow = match action.as_str() {
                        "allow" => true,
                        "deny" => false,
                        "default" if lock(open).contains_key(&number) => {
                            if let Some(window) = window {
                                window();
                            }
                            continue;
                        }
                        _ => continue,
                    };
                    // Numbers of other programs' notifications arrive as well.
                    let subject = lock(open).remove(&number);
                    if let Some(Some(subject)) = subject {
                        decide(Decision { subject, allow });
                    }
                }
                "NotificationClosed" => {
                    if let Ok((number, _)) = signal.body().deserialize::<(u32, u32)>() {
                        lock(open).remove(&number);
                    }
                }
                _ => {}
            }
        }
    });
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
