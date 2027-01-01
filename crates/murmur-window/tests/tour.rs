//! Measures every screen and every dialog: nothing is wider than the window, one
//! button at most is the main one, no command has its marks around it, and the keys
//! reach everything where it can be seen. `ONLY` and `SIZES` choose some of them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::{
    collections::BTreeSet,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use eframe::egui::{
    Key, Modifiers, Rect, Shape,
    accesskit::{Action, Role},
    pos2,
};
use egui_kittest::kittest::{AccessKitNode, By, NodeT, Queryable};
use support::{
    stage::Stage,
    tour::{INK, OVERLAYS, SIZES, Stop, VIEWS},
};

/// Rounding to pixels.
const NEAR: f32 = 1.0;
/// As many as no screen has.
const MANY: usize = 700;
/// A message of an agent, before the Human allows it.
const EXACT: &str = "The settings page needs one more field";
const WORKERS: usize = 6;

/// What is drawn, each with the part of the window where it may be.
fn shapes(stage: &Stage) -> Vec<(Rect, Shape)> {
    fn add(clip: Rect, shape: &Shape, all: &mut Vec<(Rect, Shape)>) {
        match shape {
            Shape::Vec(parts) => parts.iter().for_each(|part| add(clip, part, all)),
            shape => all.push((clip, shape.clone())),
        }
    }
    let mut all = Vec::new();
    for one in &stage.window.output().shapes {
        add(one.clip_rect, &one.shape, &mut all);
    }
    all
}

struct Seen {
    role: Role,
    name: String,
    rect: Rect,
    /// Whether Tab should stop there.
    is_stop: bool,
    id: String,
}

fn seen(node: &AccessKitNode<'_>) -> Option<Seen> {
    let rect = node.bounding_box()?;
    Some(Seen {
        role: node.role(),
        name: node.label().or_else(|| node.value()).unwrap_or_default(),
        rect: Rect::from_min_max(
            pos2(rect.x0 as f32, rect.y0 as f32),
            pos2(rect.x1 as f32, rect.y1 as f32),
        ),
        is_stop: !node.is_disabled() && is_focusable(node),
        id: format!("{:?}", node.id()),
    })
}

fn nodes(stage: &Stage) -> Vec<Seen> {
    let all = stage.window.query_all(By::new());
    all.filter_map(|node| seen(&node.accesskit_node()))
        .collect()
}

/// In a map or a choice only one is a stop, and the arrows lead to the others.
fn is_focusable(node: &AccessKitNode<'_>) -> bool {
    node.data().supports_action(Action::Focus)
}

fn widths(stage: &Stage, width: f32, found: &mut Vec<String>) {
    for node in nodes(stage) {
        let is_out = node.rect.right() > width + NEAR || node.rect.left() < -NEAR;
        // The names of the parts are in a line that the finger moves.
        if is_out && node.role != Role::Tab {
            let (role, name, rect) = (node.role, node.name, node.rect);
            found.push(format!("wider than the window: {role:?} {name:?} {rect:?}"));
        }
    }
}

fn words(stage: &Stage, found: &mut Vec<String>) {
    let mut mains = BTreeSet::new();
    let (from, _) = card(stage).unzip();
    let all = nodes(stage);
    for (index, (clip, shape)) in shapes(stage).into_iter().enumerate() {
        match shape {
            Shape::Text(text) => {
                let place = text.galley.rect.translate(text.pos.to_vec2());
                let words = text.galley.text();
                let is_out = place.right() > clip.right() + NEAR;
                if clip.intersects(place) && (text.galley.elided || is_out) {
                    println!("SHORT {words:?} {place:?}");
                }
                // What waits for a yes is shown word for word.
                if words.contains('`') && !words.starts_with(EXACT) {
                    found.push(format!("raw marks: {words:?}"));
                }
            }
            Shape::Rect(one) => {
                // What is behind a dialog was drawn before it.
                let is_here = from.is_none_or(|from| index > from);
                if INK.contains(&one.fill) && is_here {
                    // What is filled and has no name is a mark, not a button.
                    let button = all.iter().rfind(|node| node.rect == one.rect);
                    mains.extend(button.map(|node| node.name.clone()));
                }
            }
            _ => {}
        }
    }
    if mains.len() > 1 {
        found.push(format!("more than one main button: {mains:?}"));
    }
}

/// The card of the dialog that is open, and when it was drawn.
fn card(stage: &Stage) -> Option<(usize, Rect)> {
    let all = shapes(stage).into_iter().enumerate();
    let mut cards = all.filter_map(|(index, (_, shape))| {
        let Shape::Rect(one) = shape else { return None };
        let is_card = one.corner_radius.nw == 24 && one.blur_width == 0.0;
        is_card.then_some((index, one.rect))
    });
    cards.next_back()
}

fn dialog(stage: &Stage) -> Option<Rect> {
    card(stage).map(|(_, place)| place)
}

fn is_ringed(stage: &Stage, place: Rect) -> bool {
    shapes(stage).into_iter().any(|(clip, shape)| {
        let Shape::Rect(one) = shape else {
            return false;
        };
        one.stroke.width >= 1.0
            && one.stroke.color.a() > 0
            && clip.intersects(one.rect)
            && one.rect.expand(8.0).contains_rect(place.shrink(2.0))
            && one.rect.height() < place.height() + 90.0
    })
}

/// Goes through with Tab until it begins again. Returns what it did not reach.
fn walk(stage: &mut Stage, found: &mut Vec<String>) -> Vec<Seen> {
    let screen = stage.window.ctx.content_rect();
    let dialog = dialog(stage);
    let mut reached = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut is_around = false;
    for _ in 0..MANY {
        let (before, now) = step(stage, Modifiers::NONE);
        let Some(now) = now else {
            found.push(format!("the focus is lost after {before:?}"));
            continue;
        };
        if !ids.insert(now.id.clone()) {
            is_around = true;
            break;
        }
        reached.insert(place_of(&now));
        found.extend(unseen(stage, dialog.unwrap_or(screen).expand(4.0)));
    }
    if !is_around {
        found.push("Tab never comes back to the first".into());
    }
    let mut missing = nodes(stage);
    missing.retain(|node| {
        let is_pressed = matches!(
            node.role,
            Role::Button | Role::ComboBox | Role::CheckBox | Role::TextInput | Role::ListItem
        );
        // A list draws one more at each side, which the arrows reach.
        let is_seen = screen.contains_rect(node.rect);
        is_pressed && is_seen && node.is_stop && !ids.contains(&node.id)
    });
    // What is there only while something has the focus can be before it.
    for _ in 0..24 {
        reached.extend(step(stage, Modifiers::SHIFT).1.as_ref().map(place_of));
    }
    missing.retain(|node| !reached.contains(&place_of(node)));
    missing
}

/// A button can be another one for egui and the same for the Human.
fn place_of(node: &Seen) -> String {
    format!("{:?} {} {:.0}", node.role, node.name, node.rect.left())
}

fn focused(stage: &Stage) -> Option<Seen> {
    let is_it = |node: &AccessKitNode<'_>| node.is_focused() && node.bounding_box().is_some();
    let mut all = stage.window.query_all(By::new());
    all.find_map(|node| is_it(&node.accesskit_node()).then(|| seen(&node.accesskit_node()))?)
}

/// Presses Tab. Returns the name of what had the focus, and what has it now.
fn step(stage: &mut Stage, modifiers: Modifiers) -> (Option<String>, Option<Seen>) {
    let before = focused(stage).map(|node| node.name);
    stage.window.key_press_modifiers(modifiers, Key::Tab);
    for _ in 0..3 {
        stage.window.step();
    }
    (before, focused(stage))
}

/// What is wrong with how the focus is shown.
fn unseen(stage: &mut Stage, allowed: Rect) -> Option<String> {
    let is_in = |node: &Seen| allowed.contains(node.rect.center());
    if !focused(stage).is_some_and(|node| is_in(&node) && is_ringed(stage, node.rect)) {
        // It may still scroll, or a field beside it closes.
        stage.settle();
    }
    let node = focused(stage)?;
    let named = format!("{:?} {:?}", node.role, node.name);
    match is_in(&node) {
        false => Some(format!("focused and not in sight: {named}")),
        true => (!is_ringed(stage, node.rect))
            .then(|| format!("focus that cannot be seen: {named} {:?}", node.rect)),
    }
}

fn is_chosen(name: &str, word: &str) -> bool {
    let chosen = std::env::var(name);
    chosen.map_or(true, |all| all.split(',').any(|one| one == word))
}

/// What is wrong with one of them at one size.
fn look(stop: &Stop, (width, height): (f32, f32), is_over: bool) -> Vec<String> {
    let mut found = Vec::new();
    let done = catch_unwind(AssertUnwindSafe(|| {
        let mut stage = Stage::new(Some((stop.state)()), (width, height));
        (stop.open)(&mut stage);
        stage.settle();
        if is_over && dialog(&stage).is_none() {
            found.push("the dialog is not open".into());
        }
        widths(&stage, width, &mut found);
        words(&stage, &mut found);
        let mut missing = walk(&mut stage, &mut found);
        widths(&stage, width, &mut found);
        if is_over {
            for _ in 0..3 {
                if dialog(&stage).is_some() {
                    stage.key(Key::Escape);
                }
            }
            if dialog(&stage).is_some() {
                found.push("Escape does not close it".into());
            }
            // What is behind a dialog waits until it is closed.
            let behind = nodes(&stage);
            missing.retain(|node| !behind.iter().any(|one| one.id == node.id));
        }
        let missing = missing.iter();
        found.extend(missing.map(|node| {
            format!(
                "no key reaches {:?} {:?} {:?}",
                node.role, node.name, node.rect
            )
        }));
    }));
    if done.is_err() {
        found.push("nothing leads there".into());
    }
    found.dedup();
    let head = format!("{}-{width}", stop.name);
    found.iter().map(|one| format!("{head} {one}")).collect()
}

#[test]
fn every_screen_fits_and_the_keys_reach_all_of_it() {
    let mut all = Vec::new();
    for size in SIZES {
        if is_chosen("SIZES", &size.0.to_string()) {
            all.extend(VIEWS.iter().map(|stop| (stop, size, false)));
            all.extend(OVERLAYS.iter().map(|stop| (stop, size, true)));
        }
    }
    all.retain(|(stop, ..)| is_chosen("ONLY", stop.name));
    let (next, found) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                while let Some((stop, size, is_over)) =
                    all.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let wrong = look(stop, *size, *is_over);
                    found.lock().unwrap().extend(wrong);
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    found.sort();
    assert!(found.is_empty(), "{}", found.join("\n"));
}
