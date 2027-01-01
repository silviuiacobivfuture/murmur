//! There is one window. Whoever wants to open another asks the one that is open
//! to come to the front, or to go away.

use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

use eframe::egui::{self, ViewportCommand};
use murmur_client::{ClientError, Lines, Listener};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::oneshot,
    time::{sleep, timeout},
};

/// How long the window may take to answer. It draws no frames while it is
/// covered on some desktops.
const PATIENCE: Duration = Duration::from_secs(1);
/// A press so soon after the window opened was made before the Human saw it. They pressed
/// again because nothing seemed to happen, and want to see it.
const UNSEEN: Duration = Duration::from_millis(800);
/// Between two attempts to listen, at first and at most.
const RETRY: (Duration, Duration) = (Duration::from_millis(50), Duration::from_secs(5));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wish {
    /// To the front.
    Show,
    /// Away if it is in front, else to the front.
    Toggle,
    /// Away, for a new one that opens elsewhere.
    Anew,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
    Shown,
    Hidden,
    /// It closes, since this desktop lets no program come to the front by
    /// itself. A new window does.
    OpenAnother,
}

/// Beside the daemon's own address.
fn address(socket: &Path) -> PathBuf {
    let name = socket.file_stem().unwrap_or_default().to_string_lossy();
    socket.with_file_name(format!("{name}-window"))
}

fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    let mut runtime = tokio::runtime::Builder::new_current_thread();
    runtime.enable_all().build()
}

/// Asks the open window. `None` if none answers.
pub fn ask(socket: &Path, wish: Wish) -> Option<Reply> {
    let socket = socket.to_owned();
    // The caller may be in a runtime already, which allows no second one.
    let asking = std::thread::spawn(move || ask_here(&socket, wish));
    asking.join().ok()?
}

fn ask_here(socket: &Path, wish: Wish) -> Option<Reply> {
    let asked = async {
        let stream = murmur_client::connect(&address(socket)).await?;
        let mut lines = Lines::new(stream);
        lines.write(&wish).await?;
        lines.read().await
    };
    let answer = runtime()
        .ok()?
        .block_on(async { timeout(2 * PATIENCE, asked).await });
    answer.ok()?.ok()?
}

/// The window's side: wishes and where to answer them.
pub struct Wishes {
    asked: mpsc::Receiver<(Wish, oneshot::Sender<Reply>)>,
    /// When the window drew its first frame.
    opened: std::cell::OnceCell<Instant>,
}

impl Wishes {
    /// Without this, a second launch says that the window is already open.
    pub fn listen(socket: &Path, ctx: egui::Context) -> Self {
        let (send, receive) = mpsc::channel();
        let address = address(socket);
        std::thread::spawn(move || {
            let Ok(runtime) = runtime() else { return };
            runtime.block_on(serve(&address, &send, &ctx));
        });
        Self {
            asked: receive,
            opened: std::cell::OnceCell::new(),
        }
    }

    /// Call it in each frame. Returns whether the window comes from behind.
    /// `in_front` is what the desktop says, where it does.
    pub fn grant(
        &self,
        ctx: &egui::Context,
        can_raise: bool,
        in_front: impl Fn() -> Option<bool>,
    ) -> bool {
        let age = self.opened.get_or_init(Instant::now).elapsed();
        let mut is_raised = false;
        while let Ok((wish, answer)) = self.asked.try_recv() {
            let wish = meant(wish, age);
            let in_front = in_front()
                .unwrap_or_else(|| ctx.input(|input| input.viewport().focused == Some(true)));
            // One that opens comes to the front by itself.
            let in_front = in_front || age < UNSEEN;
            let reply = decide(wish, in_front, can_raise);
            if reply == Reply::Shown {
                is_raised |= !in_front;
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            let _ = answer.send(reply);
        }
        is_raised
    }
}

/// What a wish means to a window that opened so long ago.
fn meant(wish: Wish, age: Duration) -> Wish {
    match wish {
        Wish::Toggle if age < UNSEEN => Wish::Show,
        wish => wish,
    }
}

fn decide(wish: Wish, in_front: bool, can_raise: bool) -> Reply {
    match (wish, in_front) {
        (Wish::Anew, _) => Reply::OpenAnother,
        (Wish::Toggle, true) => Reply::Hidden,
        (Wish::Show, true) => Reply::Shown,
        (_, false) if can_raise => Reply::Shown,
        (_, false) => Reply::OpenAnother,
    }
}

/// Returns once the window is gone. The one before may still have the address for a
/// moment after it closed, and a window that gave up then would never answer.
async fn serve(
    address: &Path,
    wishes: &mpsc::Sender<(Wish, oneshot::Sender<Reply>)>,
    ctx: &egui::Context,
) {
    let mut pause = RETRY.0;
    loop {
        if let Ok(listener) = Listener::bind(address).await {
            pause = RETRY.0;
            if answer(listener, wishes, ctx).await.is_ok() {
                return;
            }
        }
        sleep(pause).await;
        pause = (2 * pause).min(RETRY.1);
    }
}

async fn answer(
    mut listener: Listener,
    wishes: &mpsc::Sender<(Wish, oneshot::Sender<Reply>)>,
    ctx: &egui::Context,
) -> Result<(), ClientError> {
    loop {
        let mut lines = Lines::new(listener.accept().await?);
        let Ok(Ok(Some(wish))) = timeout(PATIENCE, lines.read::<Wish>()).await else {
            continue;
        };
        let (answer, answered) = oneshot::channel();
        if wishes.send((wish, answer)).is_err() {
            return Ok(());
        }
        ctx.request_repaint();
        if let Ok(Ok(reply)) = timeout(PATIENCE, answered).await {
            let _ = lines.write(&reply).await;
        } else {
            // Covered, and not even told to draw. Everything is with the daemon.
            let _ = lines.write(&Reply::OpenAnother).await;
            std::process::exit(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortcut_shows_and_hides() {
        assert_eq!(decide(Wish::Toggle, true, true), Reply::Hidden);
        assert_eq!(decide(Wish::Toggle, false, true), Reply::Shown);
        assert_eq!(decide(Wish::Toggle, false, false), Reply::OpenAnother);
        // A click on a notification never hides it.
        assert_eq!(decide(Wish::Show, true, false), Reply::Shown);
        assert_eq!(decide(Wish::Anew, true, true), Reply::OpenAnother);
    }

    #[test]
    fn a_second_press_while_the_window_opens_does_not_hide_it() {
        let soon = Duration::from_millis(100);
        assert_eq!(meant(Wish::Toggle, soon), Wish::Show);
        assert_eq!(meant(Wish::Toggle, UNSEEN), Wish::Toggle);
        assert_eq!(meant(Wish::Anew, soon), Wish::Anew);
    }

    fn socket(of: &str, folder: &Path) -> PathBuf {
        match cfg!(windows) {
            true => format!(r"\\.\pipe\murmur-test-{of}-{}", std::process::id()).into(),
            false => folder.join("run/daemon.sock"),
        }
    }

    /// What somebody gets who asks this window until it answers.
    fn asked(socket: &Path, wishes: &Wishes, ctx: &egui::Context) -> Option<Reply> {
        let socket = socket.to_owned();
        let asking = std::thread::spawn(move || {
            // The other thread may not listen yet.
            (0..100).find_map(|_| {
                std::thread::sleep(Duration::from_millis(20));
                ask(&socket, Wish::Toggle)
            })
        });
        while !asking.is_finished() {
            wishes.grant(ctx, true, || None);
            std::thread::sleep(Duration::from_millis(5));
        }
        asking.join().unwrap()
    }

    #[test]
    fn a_second_launch_reaches_the_open_window() {
        let folder = tempfile::tempdir().unwrap();
        let socket = socket("second", folder.path());
        assert_eq!(ask(&socket, Wish::Show), None);
        let ctx = egui::Context::default();
        let wishes = Wishes::listen(&socket, ctx.clone());
        assert_eq!(asked(&socket, &wishes, &ctx), Some(Reply::Shown));
    }

    #[test]
    fn a_window_answers_also_if_the_one_before_was_slow_to_go() {
        let folder = tempfile::tempdir().unwrap();
        let socket = socket("slow", folder.path());
        let runtime = runtime().unwrap();
        let before = runtime.block_on(Listener::bind(&address(&socket))).unwrap();
        let ctx = egui::Context::default();
        let wishes = Wishes::listen(&socket, ctx.clone());
        std::thread::sleep(Duration::from_millis(300));
        drop((before, runtime));
        assert_eq!(asked(&socket, &wishes, &ctx), Some(Reply::Shown));
    }
}
