//! What the keys go through: the rows, cards and messages of a list, as they
//! were drawn. The one with the focus is marked.

use eframe::egui::{Context, FocusDirection, Id, Rect, Ui, vec2};

/// Where something is. The arrows stay in one of them.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Place {
    #[default]
    View,
    Navigation,
    /// Beside or above what is chosen in it.
    List,
    /// Is read from the end, and the arrows scroll it.
    Messages,
}

#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub id: Id,
    pub place: Place,
    pub rect: Rect,
    /// What of it can be seen.
    pub seen: Rect,
    selected: bool,
}

impl Mark {
    /// Whether something is inside. A button of words alone hangs out at the left and at the
    /// right, so that its words stand below the others.
    fn holds(&self, inside: Rect) -> bool {
        let hangs = vec2(super::button::HANGS, 0.0);
        self.rect.expand2(hangs).contains_rect(inside)
    }
}

#[derive(Clone, Default)]
struct Marks {
    /// Where the next ones are.
    place: Place,
    drawn: Vec<Mark>,
    /// Those of the last frame.
    all: Vec<Mark>,
    /// Which one was marked last, and where to go on if none is.
    last: Option<(Place, usize, Id)>,
    asked: Option<Place>,
    /// How many times the height of a list, or lines, it is to be scrolled by.
    scroll: Option<Scroll>,
    /// A choice that has the arrows for itself.
    choice: Option<Id>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scroll {
    Lines(f32),
    Pages(f32),
}

fn with<R>(ctx: &Context, change: impl FnOnce(&mut Marks) -> R) -> R {
    ctx.data_mut(|data| change(data.get_temp_mut_or_default(Id::unique("marks"))))
}

/// Begins a frame.
pub fn turn(ctx: &Context) {
    with(ctx, |marks| {
        marks.place = Place::View;
        std::mem::swap(&mut marks.all, &mut marks.drawn);
        marks.drawn.clear();
    });
}

/// Another view is shown, where nothing is marked yet.
pub fn forget(ctx: &Context) {
    with(ctx, |marks| (marks.last, marks.asked) = (None, None));
}

/// Says that the keys can go to something.
pub fn note(ui: &Ui, id: Id, rect: Rect, selected: bool) {
    let seen = rect.intersect(ui.clip_rect());
    with(ui.ctx(), |marks| {
        let place = marks.place;
        marks.drawn.push(Mark {
            id,
            place,
            rect,
            seen,
            selected,
        });
    });
}

/// Everything in it is in one place.
pub fn within<R>(ui: &mut Ui, place: Place, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let set = |ui: &Ui, place| with(ui.ctx(), |marks| std::mem::replace(&mut marks.place, place));
    let before = set(ui, place);
    let result = contents(ui);
    set(ui, before);
    result
}

fn focused(ctx: &Context) -> Option<Id> {
    ctx.memory(|memory| memory.focused())
}

/// What is marked, also by a button inside.
pub fn marked(ctx: &Context) -> Option<Mark> {
    let id = focused(ctx)?;
    let itself = with(ctx, |marks| {
        marks.all.iter().find(|mark| mark.id == id).copied()
    });
    itself.or_else(|| around(ctx, ctx.read_response(id)?.rect))
}

/// Whether nothing inside of it has the focus.
pub fn is_itself(ctx: &Context, id: Id) -> bool {
    focused(ctx) == Some(id)
}

pub fn is_drawn(ctx: &Context, id: Id) -> bool {
    with(ctx, |marks| marks.all.iter().any(|mark| mark.id == id))
}

/// What something lies in.
pub fn around(ctx: &Context, inside: Rect) -> Option<Mark> {
    with(ctx, |marks| {
        let mut all = marks.all.iter();
        all.find(|mark| mark.holds(inside)).copied()
    })
}

/// Lets the keys go on in a place where nothing is marked.
pub fn ask(ctx: &Context, place: Place) {
    with(ctx, |marks| marks.asked = Some(place));
}

/// The place that the keys are in.
pub fn place(ctx: &Context) -> Place {
    let here = focused(ctx).and_then(|id| ctx.read_response(id));
    let around = here.and_then(|response| around(ctx, response.rect));
    if let Some(mark) = around {
        return mark.place;
    }
    with(ctx, |marks| {
        let is_there = |place: &Place| marks.all.iter().any(|mark| mark.place == *place);
        let usual = [Place::List, Place::Messages, Place::View, Place::Navigation];
        let mut all = marks.asked.into_iter().chain(usual);
        all.find(is_there).unwrap_or_default()
    })
}

/// Marks the next one, or the one before. Returns whether there is any.
pub fn step(ctx: &Context, by: isize) -> bool {
    let place = place(ctx);
    let here = focused(ctx).and_then(|id| Some((id, ctx.read_response(id)?.rect)));
    let next = with(ctx, |marks| {
        let all: Vec<_> = marks.all.iter().filter(|m| m.place == place).collect();
        let last = all.len().checked_sub(1)?;
        let is_here =
            |mark: &&Mark| here.is_some_and(|(id, rect)| mark.id == id || mark.holds(rect));
        let next = match (all.iter().position(is_here), marks.last) {
            (Some(now), _) => now.saturating_add_signed(by),
            // It is read from the end.
            _ if place == Place::Messages => last,
            // If it is gone, the next is in its place.
            (None, Some((before, index, id))) if before == place => {
                all.iter().position(|mark| mark.id == id).unwrap_or(index)
            }
            _ => all.iter().position(|mark| mark.selected).unwrap_or(0),
        };
        let next = next.min(last);
        marks.last = Some((place, next, all[next].id));
        marks.asked = None;
        Some(all[next].id)
    });
    if let Some(id) = next {
        mark(ctx, id);
    }
    next.is_some()
}

/// Gives something the focus, whatever the arrows would do by themselves.
pub fn mark(ctx: &Context, id: Id) {
    ctx.memory_mut(|memory| {
        memory.move_focus(FocusDirection::None);
        memory.request_focus(id);
    });
}

pub fn scroll(ctx: &Context, by: Scroll) {
    ctx.memory_mut(|memory| memory.move_focus(FocusDirection::None));
    with(ctx, |marks| marks.scroll = Some(by));
}

/// Inside of what scrolls, for the first that asks.
pub fn follow(ui: &Ui) {
    let Some(by) = with(ui.ctx(), |marks| marks.scroll.take()) else {
        return;
    };
    let by = match by {
        Scroll::Lines(lines) => lines * 40.0,
        Scroll::Pages(pages) => pages * (ui.clip_rect().height() - 40.0),
    };
    ui.scroll_with_delta(eframe::egui::vec2(0.0, -by));
}

/// The arrows move between the parts of a choice.
pub fn note_choice(ctx: &Context, id: Id) {
    with(ctx, |marks| marks.choice = Some(id));
}

pub fn is_in_choice(ctx: &Context) -> bool {
    let id = focused(ctx);
    id.is_some() && with(ctx, |marks| marks.choice == id)
}
