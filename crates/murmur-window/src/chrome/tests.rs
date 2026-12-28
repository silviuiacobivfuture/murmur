use super::*;

const VIEWPORT: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(500.0, 400.0));

fn input(maximized: bool) -> RawInput {
    let mut input = RawInput {
        screen_rect: Some(VIEWPORT),
        ..RawInput::default()
    };
    let viewport = input.viewports.entry(input.viewport_id).or_default();
    viewport.maximized = Some(maximized);
    input
}

/// What a view that fills all its room looks like on screen.
fn filled(whole: Chrome, maximized: bool) -> (Rect, egui::epaint::RectShape) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut input = input(maximized);
    let mut chrome = Chrome::default();
    chrome.fit(&mut input, whole);
    let mut space = Rect::NOTHING;
    let mut output = ctx.run_ui(input, |ui| {
        chrome.show(ui, |ui| {
            space = ui.max_rect();
            ui.painter().rect_filled(space, 0.0, Color32::RED);
        });
    });
    chrome.trim(&mut output, VIEWPORT);
    output.textures_delta.clear();
    let mut shapes = output.shapes.into_iter().map(|clipped| clipped.shape);
    let shape = shapes.find_map(|shape| match shape {
        Shape::Rect(shape) if shape.fill == Color32::RED => Some(shape),
        _ => None,
    });
    (space, shape.unwrap())
}

#[test]
fn views_fill_the_round_window_up_to_its_edge() {
    let (space, shape) = filled(Chrome::drawn(true), false);
    assert_eq!(space.top(), SHADE + STRIP);
    assert_eq!(shape.rect, VIEWPORT.shrink(SHADE));
    assert_eq!(shape.corner_radius, CornerRadius::same(12));
}

#[test]
fn a_window_that_fills_the_screen_has_no_shadow() {
    let (_, shape) = filled(Chrome::drawn(true), true);
    assert_eq!(shape.rect, VIEWPORT);
    assert_eq!(shape.corner_radius, CornerRadius::ZERO);
}

#[test]
fn a_window_with_a_title_bar_is_left_alone() {
    let (space, shape) = filled(Chrome::default(), false);
    assert_eq!((space, shape.rect), (VIEWPORT, VIEWPORT));
}

#[test]
fn every_edge_and_corner_has_its_grip() {
    let frame = VIEWPORT.shrink(SHADE);
    let at = |x: f32, y: f32| {
        let grips = grips(frame, SHADE);
        let hit = grips.iter().rev().find(|grip| grip.3.contains(pos2(x, y)));
        hit.map(|grip| grip.0)
    };
    assert_eq!(at(26.0, 26.0), Some("nw"));
    assert_eq!(at(474.0, 26.0), Some("ne"));
    assert_eq!(at(26.0, 374.0), Some("sw"));
    assert_eq!(at(474.0, 374.0), Some("se"));
    assert_eq!(at(250.0, 26.0), Some("n"));
    assert_eq!(at(250.0, 390.0), Some("s"));
    assert_eq!(at(10.0, 200.0), Some("w"));
    assert_eq!(at(480.0, 200.0), Some("e"));
    assert_eq!(at(250.0, 200.0), None);
    // The button to close the window is not covered.
    assert_eq!(at(460.0, 40.0), None);
}

/// What a press at a place asks for, and a move after it.
fn pressed(at: egui::Pos2, moved: egui::Vec2) -> Vec<Asked> {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let to = at + moved;
    let steps = [
        egui::Event::PointerMoved(at),
        button(at, true),
        egui::Event::PointerMoved(to),
        button(to, false),
    ];
    let mut chrome = Chrome::default();
    let mut asked = Vec::new();
    for event in steps {
        let mut input = input(false);
        input.events.push(event);
        chrome.fit(&mut input, Chrome::drawn(true));
        let mut output = ctx.run_ui(input, |ui| asked.extend(chrome.show(ui, |_| {})));
        output.textures_delta.clear();
    }
    asked
}

#[test]
fn the_mouse_moves_resizes_and_closes_it() {
    let far = vec2(30.0, 30.0);
    let top = pos2(200.0, SHADE + 12.0);
    assert_eq!(pressed(top, far), [Asked::Drag]);
    assert_eq!(
        pressed(pos2(SHADE - 5.0, 200.0), egui::Vec2::ZERO),
        [Asked::Drag]
    );
    let close = pos2(500.0 - SHADE - 18.0, SHADE + 16.0);
    assert_eq!(pressed(close, egui::Vec2::ZERO), [Asked::Close]);
    assert_eq!(pressed(pos2(200.0, 200.0), far), []);
}
