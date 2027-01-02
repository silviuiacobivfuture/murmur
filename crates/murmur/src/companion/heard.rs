//! How commands that no terminal shows tell the Human something, and what becomes of it.

use murmur_client::Client;
use murmur_core::{Diagnostic, Popups};
use murmur_desktop::{
    DesktopError,
    notify::{Channel, Notifier, words},
};
use murmur_proto::{Activity, BoxStyle, Failure, LogAsk, Request, Status};

use super::{PATIENCE, follow, options, windows};
use crate::{failure, settings::Settings};

/// What became of a notice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Heard {
    /// For the log, after "The Human was told".
    pub(crate) how: String,
    /// Why the usual way did not work.
    pub(crate) why: Option<Failure>,
}

impl Heard {
    fn by(how: &str) -> Self {
        Self {
            how: how.into(),
            why: None,
        }
    }
}

/// Runs in a thread of its own, since callers may be in a runtime already, where nothing may
/// wait.
fn apart<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static) -> Option<T> {
    let asked = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread();
        let runtime = { runtime }.enable_all().build().ok()?;
        Some(runtime.block_on(work))
    });
    asked.join().ok().flatten()
}

/// Shows it in a box of murmur, if the desktop part runs. Waits until it is there. `anyway`:
/// also if the Human chose the notifications of the system.
fn in_a_box(title: &str, body: &str, anyway: bool) -> bool {
    if !anyway && Settings::load().screen.style != BoxStyle::Murmur {
        return false;
    }
    let (title, body) = (title.to_owned(), body.to_owned());
    apart(async move { windows::say(&title, &body, anyway).await }).unwrap_or(false)
}

/// Tries all ways, best first.
fn tell(
    title: &str,
    body: &str,
    send: impl FnOnce(&mut Notifier) -> Result<Option<Channel>, DesktopError>,
) -> Heard {
    if in_a_box(title, body, false) {
        return Heard::by("in a box of murmur");
    }
    let mut notifier = Notifier::new(options(None), |_| {});
    let sent = send(&mut notifier);
    let why = notifier.take_missed();
    // The notifications of the system do not work, so its own box is better than none.
    if why.is_some() && in_a_box(title, body, true) {
        return Heard {
            why,
            ..Heard::by("in a box of murmur")
        };
    }
    let how = match &sent {
        Ok(Some(Channel::SystemNotification)) => "in a notification",
        Ok(Some(Channel::CursorBadge | Channel::Card)) => "in a box of murmur",
        Ok(Some(Channel::StatusBar)) => "in the status bar",
        Ok(Some(Channel::NextCommand)) => "nothing until the next command of murmur",
        Ok(None) => "nothing, since this type is off",
        Err(_) => "nothing",
    };
    Heard {
        why: why.or_else(|| sent.as_ref().err().map(failure)),
        ..Heard::by(how)
    }
}

/// For errors of commands that no terminal shows.
pub fn show_problem(problem: Failure) {
    let (title, body) = words(&problem);
    let heard = tell(&title, &body, |notifier| {
        let used = notifier.notify(&Activity::Problem(problem))?;
        Ok(used.first().copied())
    });
    // So that the log and the other machines say it.
    if let Some(failure) = heard.why {
        apart(async move {
            let asked = async {
                let mut client = Client::connect(&murmur_client::default_path()).await.ok()?;
                let request = Request::Log(LogAsk::NotShown { failure });
                client.request(&request).await.ok()
            };
            let _ = tokio::time::timeout(PATIENCE, asked).await;
        });
    }
}

/// Says that something was done. With notifications off, only errors are told.
pub async fn tell_if_wanted(title: &str, body: impl Fn(Option<&Status>) -> String) -> Heard {
    let status = async {
        let mut client = Client::connect(&murmur_client::default_path()).await?;
        follow::ask_status(&mut client).await
    };
    let status = tokio::time::timeout(PATIENCE, status).await;
    let status = status.ok().and_then(Result::ok);
    let is_off = |status: &Status| status.popups == Popups::Off;
    if status.as_ref().is_some_and(is_off) {
        return Heard::by("nothing, since notifications are off");
    }
    let body = body(status.as_ref());
    tell(title, &body, |notifier| notifier.tell(title, &body))
}

/// Says that the program in front takes no files, with buttons that save them. Only the
/// companion stays to hear the answer. `without` is for a notice that has no buttons.
pub async fn offer_files((title, body): (&str, &str), without: (&str, &str)) -> Heard {
    match windows::offer(title, body).await {
        true => Heard::by("with buttons to save the files"),
        false => tell_if_wanted(without.0, |_| without.1.to_owned()).await,
    }
}

/// Why the system can show no notifications here. Shows none.
pub(crate) fn cannot_show() -> Option<Failure> {
    let error = Notifier::new(options(None), |_| {}).check_system().err()?;
    Some(Failure {
        code: error.code().into(),
        ..failure(&error)
    })
}
