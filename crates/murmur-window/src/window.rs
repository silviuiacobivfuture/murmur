//! Opens the native window, once.

use std::{
    fs::{File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use eframe::egui::{Context, IconData, Rect, Ui, ViewportBuilder, X11WindowType, pos2, vec2};
use winit::dpi::{PhysicalPosition, PhysicalSize};

use crate::{
    App, Options, WindowError, i3, pointer,
    single::{self, Reply, Wish, Wishes},
};

/// The X11 class, for i3 rules such as `for_window [class="^murmur$"]`.
pub const CLASS: &str = "murmur";

/// How often to look for a window that another launch is still opening, or
/// that is closing.
const PATIENCE: u32 = 30;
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

/// Shows the window and returns when it is closed. If it is already open, that
/// window does what is wished. Must be called on the main thread.
pub fn run(options: Options, wish: Wish) -> Result<Outcome, WindowError> {
    if !is_possible() {
        return Err(WindowError::NoDisplay);
    }
    // Held until the window closes. The system releases it after a crash too.
    let path = lock_file(&options);
    let mut waited = 0;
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
            Some(Reply::OpenAnother) | None => {}
        }
        waited += 1;
        if waited > PATIENCE {
            return Err(WindowError::AlreadyOpen);
        }
        std::thread::sleep(PAUSE);
    };
    let in_i3 = i3::is_running();
    let viewport = ViewportBuilder::default()
        .with_title("murmur")
        .with_app_id(CLASS)
        .with_min_inner_size([360.0, 300.0])
        .with_icon(Arc::new(icon()));
    let native = eframe::NativeOptions {
        viewport: if in_i3 {
            // i3 floats dialogs without any rule in its configuration.
            let dialog = viewport.with_window_type(X11WindowType::Dialog);
            dialog.with_inner_size([1120.0, 740.0])
        } else {
            viewport.with_inner_size(PANE)
        },
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        CLASS,
        native,
        Box::new(move |context| {
            let ctx = &context.egui_ctx;
            let wishes = Wishes::listen(&options.socket, ctx.clone());
            let app = App::new(ctx, options)?;
            // On Wayland the display for X11 programs knows nothing of it.
            let pointer = (!is_wayland()).then(pointer::from_display).flatten();
            Ok(Box::new(Shown {
                app: match pointer {
                    Some(pointer) => app.with_pointer(pointer),
                    None => app,
                },
                wishes,
                is_placed: in_i3,
                was_in_front: false,
            }))
        }),
    )
    .map_err(|error| WindowError::Open(error.to_string()))?;
    Ok(Outcome::Closed)
}

/// Its size until the screen is known.
const PANE: [f32; 2] = [560.0, 760.0];

/// The window with what only the real one needs.
struct Shown {
    app: App,
    wishes: Wishes,
    /// At the right edge of the screen. i3 decides about that itself.
    is_placed: bool,
    was_in_front: bool,
}

impl eframe::App for Shown {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        if !self.is_placed {
            self.is_placed = place(frame);
        }
        let in_front = ctx.input(|input| input.viewport().focused == Some(true));
        // Behind others it may draw no frame any more, and then ends at once.
        if self.was_in_front && !in_front {
            self.app.keep_drafts();
        }
        self.was_in_front = in_front;
        self.wishes.grant(ctx, !is_wayland());
        self.app.update(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.keep_drafts();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.app.ui(ui);
    }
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
    let _ = window.request_inner_size(PhysicalSize::new(pane.width(), pane.height()));
    // Wayland does not let programs choose this.
    window.set_outer_position(PhysicalPosition::new(pane.left(), pane.top()));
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

/// Two overlapping speech marks, drawn here so that no image file is needed.
fn icon() -> IconData {
    const SIDE: u32 = 64;
    let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let inside = |cx: f32, cy: f32, r: f32| {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0)
            };
            let (back, front) = (inside(25.0, 27.0, 20.0), inside(41.0, 39.0, 18.0));
            let color = if front > 0.0 {
                [130, 170, 245]
            } else {
                [90, 110, 150]
            };
            rgba.extend(color);
            rgba.push((back.max(front) * 255.0) as u8);
        }
    }
    IconData {
        rgba,
        width: SIDE,
        height: SIDE,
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
