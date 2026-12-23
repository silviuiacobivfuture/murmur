//! Renders the badge without a display, to look at and to check.

use super::{draw::draw, layout::layout, state::*};

fn view(mark: Mark, way: (bool, bool), title: &str, detail: &str, progress: Option<f32>) -> View {
    View {
        mark,
        sending: way.0,
        receiving: way.1,
        title: title.into(),
        detail: detail.into(),
        progress,
    }
}

fn examples() -> Vec<View> {
    let (up, down, both) = ((true, false), (false, true), (true, true));
    vec![
        view(Mark::Active, up, "laptop", "8%", Some(0.08)),
        view(Mark::Active, down, "build-box", "64%", Some(0.64)),
        view(Mark::Active, both, "3 machines", "41%", Some(0.41)),
        view(Mark::Active, up, "gaming-station", "", None),
        view(Mark::Active, both, "2 machines", "5 items", None),
        view(Mark::Done, up, "laptop", "sent", None),
        view(Mark::Done, down, "spark-06c0", "received", None),
        view(Mark::Approval, (false, false), "laptop", "asks you", None),
        view(Mark::Failed, up, "nas", "failed", None),
        view(
            Mark::Active,
            up,
            &"long-machine-name".repeat(3),
            "12%",
            Some(0.12),
        ),
    ]
}

/// Set `MURMUR_BADGE_PREVIEW` to a folder to get the picture as a file.
#[test]
fn every_state_is_drawn() {
    for scale in [1.0, 1.5, 2.0, 4.0] {
        let mut pictures = Vec::new();
        for view in examples() {
            let picture = draw(&view, &layout(&view), scale).unwrap();
            // Round corners are clear, the middle is not.
            assert_eq!(picture.pixel(0, 0).unwrap().alpha(), 0);
            let middle = picture.pixel(picture.width() / 2, picture.height() / 2);
            assert!(middle.unwrap().alpha() > 230);
            pictures.push(picture);
        }
        let distinct: std::collections::HashSet<_> = pictures.iter().map(|p| p.data()).collect();
        assert_eq!(distinct.len(), pictures.len());
        if let Some(folder) = std::env::var_os("MURMUR_BADGE_PREVIEW") {
            save(&pictures, scale, folder.as_ref());
        }
    }
}

fn save(pictures: &[tiny_skia::Pixmap], scale: f32, folder: &std::path::Path) {
    let step = (40.0 * scale) as i32;
    let side = (290.0 * scale) as u32;
    let height = step as u32 * pictures.len() as u32;
    let mut sheet = tiny_skia::Pixmap::new(side * 2, height).unwrap();
    let mut ground = tiny_skia::Paint::default();
    for (x, grey) in [(0, 245), (side, 30)] {
        ground.set_color_rgba8(grey, grey, grey, 255);
        let half = tiny_skia::Rect::from_xywh(x as f32, 0.0, side as f32, height as f32).unwrap();
        sheet.fill_rect(half, &ground, tiny_skia::Transform::identity(), None);
        for (row, picture) in pictures.iter().enumerate() {
            sheet.draw_pixmap(
                x as i32 + step / 4,
                row as i32 * step + step / 8,
                picture.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                tiny_skia::Transform::identity(),
                None,
            );
        }
    }
    sheet
        .save_png(folder.join(format!("badge-{scale}.png")))
        .unwrap();
}
