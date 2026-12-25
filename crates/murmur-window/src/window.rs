//! Opens the native window, once.

use std::{
    fs::{File, OpenOptions, TryLockError},
    path::Path,
    sync::Arc,
    time::Duration,
};

use eframe::egui::{IconData, Ui, ViewportBuilder, X11WindowType};

use crate::{App, Options, WindowError, i3, pointer};

/// The X11 class, for i3 rules such as `for_window [class="^murmur$"]`.
pub const CLASS: &str = "murmur";

/// How long to wait for a window that another launch is still opening.
const PATIENCE: u32 = 20;
const PAUSE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The window was shown and has been closed.
    Closed,
    /// It was already open and has the focus now.
    Focused,
}

/// Shows the window and returns when it is closed. If it is already open, that
/// window gets the focus instead. Must be called on the main thread.
pub fn run(options: Options) -> Result<Outcome, WindowError> {
    if !i3::is_running() {
        return Err(WindowError::NoI3);
    }
    // Held until the window closes. The system releases it after a crash too.
    let Some(_lock) = lock(&options.socket.with_file_name("window.lock"))? else {
        for _ in 0..PATIENCE {
            if i3::focus(CLASS) {
                return Ok(Outcome::Focused);
            }
            std::thread::sleep(PAUSE);
        }
        return Err(WindowError::AlreadyOpen);
    };
    let native = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("murmur")
            .with_app_id(CLASS)
            // i3 floats dialogs without any rule in its configuration.
            .with_window_type(X11WindowType::Dialog)
            .with_inner_size([1120.0, 740.0])
            .with_min_inner_size([360.0, 300.0])
            .with_icon(Arc::new(icon())),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        CLASS,
        native,
        Box::new(move |context| {
            let app = App::new(&context.egui_ctx, options)?;
            Ok(Box::new(match pointer::from_display() {
                Some(pointer) => app.with_pointer(pointer),
                None => app,
            }))
        }),
    )
    .map_err(|error| WindowError::Open(error.to_string()))?;
    Ok(Outcome::Closed)
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        self.update(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        App::ui(self, ui);
    }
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
