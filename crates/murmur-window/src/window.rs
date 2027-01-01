//! Opens the native window, once.

use std::{
    ffi::OsStr,
    fs::{File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Context, FullOutput, OutputCommand, RawInput, Rect, Ui, ViewportCommand, Visuals, pos2,
    vec2,
};

use crate::{
    App, Options, WindowError,
    chrome::{self, Asked},
    i3, motion,
    native::{self, Kind},
    pointer,
    prefs::{At, Prefs},
    screen,
    single::{self, Reply, Wish, Wishes},
};

/// The X11 class, for i3 rules such as `for_window [class="^murmur$"]`.
pub const CLASS: &str = "murmur";

/// How often to look for a window that another launch is still opening, or
/// that is closing. The first window can take long on a slow or busy computer.
const PATIENCE: Duration = Duration::from_secs(15);
const PAUSE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The window was shown and has been closed.
    Closed,
    /// It was already open and is in front now.
    Focused,
    /// It was in front and is gone now.
    Hidden,
}

/// Whether this process can open a window at all.
pub fn is_possible() -> bool {
    let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    cfg!(any(target_os = "macos", windows)) || set("DISPLAY") || is_wayland()
}

fn is_wayland() -> bool {
    cfg!(target_os = "linux")
        && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty())
}

/// Chooses where the window opens from now on. One that is open takes no note
/// of it, so ask it for `Wish::Anew`.
pub fn remember(at: At, options: &Options) -> Result<(), WindowError> {
    let Some(path) = &options.preferences else {
        return Ok(());
    };
    let mut prefs = Prefs::load(Some(path));
    prefs.at = Some(at);
    let failed = |error| WindowError::Preferences(format!("{}: {error}", path.display()));
    prefs.save(path).map_err(failed)
}

/// Shows the window and returns when it is closed. If it is already open, that
/// window does what is wished. Must be called on the main thread.
pub fn run(options: Options, mut wish: Wish) -> Result<Outcome, WindowError> {
    if !is_possible() {
        return Err(WindowError::NoDisplay);
    }
    // Held until the window closes. The system releases it after a crash too.
    let path = lock_file(&options);
    let since = Instant::now();
    let _lock = loop {
        if let Some(lock) = lock(&path)? {
            break lock;
        }
        match single::ask(&options.socket, wish) {
            Some(Reply::Shown) => {
                // i3 only marks windows that ask to be in front.
                i3::focus(CLASS);
                return Ok(Outcome::Focused);
            }
            Some(Reply::Hidden) => return Ok(Outcome::Hidden),
            Some(Reply::OpenAnother) => {}
            // Another one is about to open. It must not hide at once.
            None if wish == Wish::Toggle => wish = Wish::Show,
            None => {}
        }
        if since.elapsed() > PATIENCE {
            return Err(WindowError::AlreadyOpen);
        }
        std::thread::sleep(PAUSE);
    };
    let kind = if i3::is_running() {
        Kind::InI3
    } else {
        match Prefs::load(options.preferences.as_deref()).at() {
            At::Middle => Kind::Floating(screen::system::chrome(is_wayland())),
            At::Edge => Kind::Pane,
        }
    };
    eframe::run_native(
        CLASS,
        native::options(kind),
        Box::new(move |context| {
            let ctx = &context.egui_ctx;
            // Agents write any sign. One that no font has is a box, never the end.
            ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            let wishes = Wishes::listen(&options.socket, ctx.clone());
            motion::learn();
            let mut app = App::new(ctx, options)?;
            // On Wayland the display for X11 programs knows nothing of it.
            if let Some(pointer) = (!is_wayland()).then(pointer::from_display).flatten() {
                app = app.with_pointer(pointer);
            }
            app.in_i3 = kind == Kind::InI3;
            if let (Kind::Floating(chrome), Some(window)) = (kind, context.winit_window()) {
                app.chrome = chrome;
                screen::system::prepare(window, chrome.shade);
            }
            Ok(Box::new(Shown {
                app,
                wishes,
                kind,
                is_placed: kind == Kind::InI3,
                was_in_front: false,
                asks: if let Kind::Floating(_) = kind {
                    ASKS
                } else {
                    0
                },
                is_dragged: false,
            }))
        }),
    )
    .map_err(|error| WindowError::Open(error.to_string()))?;
    Ok(Outcome::Closed)
}

/// How often a floating window asks for the focus when it opens, and how long
/// it waits in between. A window that is not on screen yet is not heard.
const ASKS: u8 = 20;
const ASK_AGAIN: Duration = Duration::from_millis(30);

/// The window with what only the real one needs.
struct Shown {
    app: App,
    wishes: Wishes,
    kind: Kind,
    /// In its place on the screen. i3 decides about that itself.
    is_placed: bool,
    was_in_front: bool,
    /// How often it may still ask for the focus.
    asks: u8,
    /// The system began to move or resize it.
    is_dragged: bool,
}

impl Shown {
    /// Brings a window that opens to the front, where typing works at once.
    fn ask_for_focus(&mut self, ctx: &Context, in_front: bool) {
        if in_front {
            self.asks = 0;
        } else if self.asks > 0 {
            self.asks -= 1;
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            ctx.request_repaint_after(ASK_AGAIN);
        }
    }
}

impl eframe::App for Shown {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        if !self.is_placed {
            self.is_placed = match (self.kind, frame.winit_window()) {
                (Kind::Floating(chrome), Some(window)) => {
                    screen::place(window, chrome.shade, false);
                    true
                }
                _ => place(frame),
            };
        }
        let in_front = ctx.input(|input| input.viewport().focused == Some(true));
        // Behind others it may draw no frame any more, and then ends at once.
        if self.was_in_front && !in_front {
            self.app.keep_drafts();
        }
        self.was_in_front = in_front;
        let window = frame.winit_window();
        let is_raised = self.wishes.grant(ctx, !is_wayland(), || {
            window.and_then(|window| screen::system::is_in_front(window))
        });
        if let Some(window) = window.filter(|_| is_raised && self.kind != Kind::InI3) {
            screen::system::raise(window);
        }
        if let (Kind::Floating(chrome), Some(window)) = (self.kind, window) {
            if is_raised {
                // To the screen where the Human is now.
                screen::place(window, chrome.shade, true);
            }
            self.ask_for_focus(ctx, in_front);
        }
        self.app.update(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.keep_drafts();
        if self.was_in_front && self.app.chrome.is_floating() {
            screen::system::leave();
        }
    }

    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        if let Kind::Floating(whole) = self.kind {
            self.app.chrome.fit(input, whole);
            if std::mem::take(&mut self.is_dragged) {
                chrome::let_go(ctx, input);
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let chrome = self.app.chrome;
        match chrome.show(ui, |ui| self.app.ui(ui)) {
            Some(Asked::Close) => self.app.close(ui.ctx()),
            Some(Asked::Drag) => {
                self.is_dragged = true;
                ui.ctx().request_repaint();
            }
            None => {}
        }
    }

    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        self.app.chrome.trim(output, ctx.viewport_rect());
        for command in &output.platform_output.commands {
            if let OutputCommand::OpenUrl(link) = command {
                open_link(link.url.clone());
            }
        }
    }

    fn clear_color(&self, visuals: &Visuals) -> [f32; 4] {
        match self.app.chrome.shade > 0.0 {
            true => [0.0; 4],
            false => visuals.panel_fill.to_normalized_gamma_f32(),
        }
    }
}

/// Opens a page in the browser, which may take a while to start. If there is
/// none, the address on the button still says where to go.
fn open_link(url: String) {
    std::thread::spawn(move || murmur_client::browser::open(OsStr::new(&url)));
}

/// Puts the window at the right edge. Returns false until that is possible.
fn place(frame: &eframe::Frame) -> bool {
    let Some(window) = frame.winit_window() else {
        return false;
    };
    let Some(monitor) = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
    else {
        return false;
    };
    let scale = window.scale_factor() as f32;
    let (corner, size) = (monitor.position(), monitor.size());
    let screen = Rect::from_min_size(
        pos2(corner.x as f32, corner.y as f32) / scale,
        vec2(size.width as f32, size.height as f32) / scale,
    );
    // In pixels, since egui may still be adapting its own scale.
    let pane = pane(screen) * scale;
    screen::system::put(window, pane / screen::system::pixels_per_unit(window));
    true
}

/// The part of a screen that the window takes, with room for a menu bar, a
/// title bar and a dock or taskbar.
fn pane(screen: Rect) -> Rect {
    let width = (screen.width() * 0.4)
        .clamp(420.0, 760.0)
        .min(screen.width());
    let height = (screen.height() - 130.0).clamp(300.0, 1400.0);
    let left = screen.right() - width - 8.0;
    Rect::from_min_size(
        pos2(left.max(screen.left()), screen.top() + 40.0),
        vec2(width, height),
    )
}

/// In murmur's data folder, since a socket on Windows is in no folder.
fn lock_file(options: &Options) -> PathBuf {
    let beside = options.preferences.as_ref().unwrap_or(&options.socket);
    beside.with_file_name("window.lock")
}

/// Returns `None` if another window has the lock.
fn lock(path: &Path) -> Result<Option<File>, WindowError> {
    let failed = |error: std::io::Error| WindowError::Lock(format!("{}: {error}", path.display()));
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(failed)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(failed(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pane_is_at_the_right_edge_of_any_screen() {
        for (x, y, width, height) in [
            (0.0, 0.0, 1440.0, 900.0),
            (-1920.0, 200.0, 1920.0, 1080.0),
            (0.0, 0.0, 400.0, 500.0),
        ] {
            let screen = Rect::from_min_size(pos2(x, y), vec2(width, height));
            let pane = pane(screen);
            assert!(pane.left() >= screen.left(), "{pane:?}");
            assert!(pane.bottom() <= screen.bottom(), "{pane:?}");
            assert!(screen.right() - pane.right() <= 8.0, "{pane:?}");
        }
    }

    #[test]
    fn only_one_window_gets_the_lock() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("run/window.lock");
        let first = lock(&path).unwrap();
        assert!(first.is_some());
        assert!(lock(&path).unwrap().is_none());
        drop(first);
        assert!(lock(&path).unwrap().is_some());
    }

    #[test]
    fn an_unusable_folder_is_explained() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("file");
        std::fs::write(&file, "").unwrap();
        assert!(matches!(lock(&file.join("x")), Err(WindowError::Lock(_))));
    }
}
