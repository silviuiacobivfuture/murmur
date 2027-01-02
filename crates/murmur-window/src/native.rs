//! How the window is asked for: for i3, as a pane, or floating.

use std::sync::Arc;

use eframe::egui::{IconData, ViewportBuilder, X11WindowType, vec2};

use crate::{chrome::Chrome, screen, window::CLASS};

/// How the window stands on the desktop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// i3 decides.
    InI3,
    Pane,
    Floating(Chrome),
}

pub fn options(kind: Kind) -> eframe::NativeOptions {
    let least = vec2(360.0, 300.0);
    let viewport = ViewportBuilder::default()
        .with_title("murmur")
        .with_app_id(CLASS)
        .with_min_inner_size(least)
        .with_icon(Arc::new(icon()));
    let viewport = match kind {
        // i3 floats dialogs without any rule in its configuration.
        Kind::InI3 => viewport
            .with_window_type(X11WindowType::Dialog)
            .with_inner_size(screen::SIZE),
        Kind::Pane => viewport.with_inner_size(PANE),
        Kind::Floating(chrome) => {
            let shade = vec2(2.0, 2.0) * chrome.shade;
            let viewport = viewport
                .with_min_inner_size(least + shade)
                .with_inner_size(screen::SIZE + shade);
            if cfg!(target_os = "macos") {
                // Its title bar is there, empty and without colour. Only so does
                // macOS give the window its corners, edge and shadow, and let it
                // be resized.
                viewport
                    .with_fullsize_content_view(true)
                    .with_titlebar_shown(false)
                    .with_title_shown(false)
                    .with_titlebar_buttons_shown(false)
            } else {
                viewport
                    .with_decorations(false)
                    .with_transparent(chrome.shade > 0.0)
            }
        }
    };
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut native = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    if let Kind::Floating(_) = kind {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS as _};
        // Neither in the Dock nor among the programs of Cmd+Tab.
        native.event_loop_builder = Some(Box::new(|builder| {
            builder.with_activation_policy(ActivationPolicy::Accessory);
        }));
        native.window_builder = Some(Box::new(screen::system::before));
    }
    native
}

/// For a program that only shows cards. Its own window is one clear point: the cards
/// have windows of their own, and a hidden one would draw none of them.
pub fn for_cards() -> eframe::NativeOptions {
    let viewport = crate::cards::builder()
        .with_title("murmur")
        .with_inner_size([1.0, 1.0])
        .with_position([0.0, 0.0])
        .with_mouse_passthrough(true);
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut native = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS as _};
        native.event_loop_builder = Some(Box::new(|builder| {
            builder
                .with_activation_policy(ActivationPolicy::Accessory)
                .with_activate_ignoring_other_apps(false);
        }));
    }
    native
}

/// Its size until the screen is known.
const PANE: [f32; 2] = [560.0, 760.0];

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
