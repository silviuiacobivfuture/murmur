//! The part at the bottom of a view, such as the field of a conversation. What was
//! just done is said above it, in room of its own, so that it covers no words.

use eframe::egui::{Align2, Area, Context, Frame, Id, Margin, Panel, Pos2, Ui, vec2};

use crate::theme;

fn wanted() -> Id {
    Id::unique("foot makes room")
}

fn place() -> Id {
    Id::unique("foot place")
}

pub fn foot<R>(ui: &mut Ui, id: &str, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let pass = ui.ctx().cumulative_pass_nr();
    let note: Option<(u64, f32)> = ui.data(|data| data.get_temp(wanted()));
    let note = note.filter(|(since, _)| since + 1 >= pass);
    let room = note.map_or(0.0, |(_, height)| height + 8.0);
    let shown = Panel::bottom(Id::unique(id))
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().inner_margin(Margin {
            top: 12 + room.min(110.0) as i8,
            bottom: if theme::is_small(ui) { 8 } else { 16 },
            ..Margin::ZERO
        }))
        .show(ui, contents);
    let at = shown.response.rect.center_top();
    ui.data_mut(|data| data.insert_temp(place(), (pass, at)));
    shown.inner
}

/// Puts a note into room of its own above the part at the bottom, if the view has one.
pub fn above_foot(ctx: &Context, note: Area, name: Id) -> Option<Area> {
    let pass = ctx.cumulative_pass_nr();
    let (of, at): (u64, Pos2) = ctx.data(|data| data.get_temp(place()))?;
    // Some notes are drawn before the view.
    if of + 1 < pass {
        return None;
    }
    // It is measured in its first frame, and has its room in the next one.
    let height = ctx.memory(|memory| memory.area_rect(name));
    let height = height.map_or(44.0, |rect| rect.height());
    let before: Option<(u64, f32)> = ctx.data(|data| data.get_temp(wanted()));
    ctx.data_mut(|data| data.insert_temp(wanted(), (pass, height)));
    if before.is_none_or(|(since, known)| since + 1 < pass || known != height) {
        ctx.request_repaint();
    }
    Some(
        note.pivot(Align2::CENTER_TOP)
            .fixed_pos(at + vec2(0.0, 8.0)),
    )
}
