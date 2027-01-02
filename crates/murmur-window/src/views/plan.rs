//! How full the context of an agent is, and how much of the subscription is used, as small
//! bars. They come with the state of the room, so they need no PIN. The page has the same
//! in `drive/gauges.js`.

use eframe::egui::{Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use murmur_core::Address;
use murmur_proto::{
    ClaudeScreen, ContextUse, Fill, NoPlan, PLAN_WINDOWS, PlanUse, Status, WindowNow,
};

use crate::{
    app::App,
    driving::Seat,
    icons, kit,
    overlays::{Overlay, claude, skills, usage::UsageSheet},
    text,
    theme::{self, Palette, Tone},
    views::machines,
};

const GAP: f32 = 16.0;
const WIDEST: f32 = 560.0;
const BAR: f32 = 5.0;
/// For a place with no space, in the order of `PLAN_WINDOWS`.
const SHORT: [&str; 2] = ["5 h", "7 d"];

/// The colour and the sign of a fill. There is a word too, see `Fill::word`.
pub fn look(percent: u32) -> Option<(&'static str, Tone)> {
    match Fill::of(percent) {
        Fill::Free => None,
        Fill::Nearly => Some((icons::WARNING, Tone::Warn)),
        Fill::Full => Some((icons::WARNING_CIRCLE, Tone::Bad)),
    }
}

/// One bar with what is above it.
struct Gauge {
    name: &'static str,
    percent: Option<u32>,
    /// In place of the number.
    missing: &'static str,
}

impl Gauge {
    fn said(&self, whole: &str, resets: Option<u64>) -> String {
        let Some(percent) = self.percent else {
            return format!("{whole}: {}", self.missing);
        };
        let fill = Fill::of(percent).word();
        let fill = fill.map_or_else(String::new, |word| format!(", {word}"));
        let again = resets.map(|at| format!(", begins again {}", text::since(at, text::now())));
        format!(
            "{whole}: {percent} percent{fill}{}",
            again.unwrap_or_default()
        )
    }

    fn draw(&self, ui: &Ui, place: Rect, is_old: bool) {
        let p = Palette::of(ui);
        let painter = ui.painter().with_clip_rect(place.intersect(ui.clip_rect()));
        let small = theme::regular(theme::SMALL);
        let mut left = place.left();
        let mut word = |text: &str, font, color| {
            let galley = painter.layout_no_wrap(text.to_owned(), font, color);
            let at = pos2(left, place.top() + 8.0 - galley.size().y / 2.0);
            left += galley.size().x + 4.0;
            painter.galley(at, galley, color);
        };
        word(self.name, small.clone(), p.soft);
        let look = self.percent.and_then(look);
        if let Some((glyph, tone)) = look {
            word(glyph, theme::icon(theme::SMALL), p.tone(tone));
        }
        match self.percent {
            Some(percent) => word(&format!("{percent}%"), theme::medium(theme::SMALL), p.text),
            None => word(self.missing, small, p.text),
        }
        let color = look.map_or(p.accent, |(_, tone)| p.tone(tone));
        let color = if is_old {
            color.gamma_multiply(0.6)
        } else {
            color
        };
        let share = self.percent.unwrap_or(0).min(100) as f32 / 100.0;
        let at = pos2(place.left(), place.bottom() - BAR);
        machines::bar(ui, at, place.width(), (share, color));
    }
}

fn of(status: &Status, who: &Address, now: u64) -> (Vec<Gauge>, String, bool) {
    let context = Gauge {
        name: "Context",
        percent: status.context_of(who).and_then(ContextUse::percent),
        missing: "not known",
    };
    let mut said = vec![context.said("Context", None)];
    let mut all = vec![context];
    let mut is_old = false;
    match status.plan_of(who) {
        Err(why) => {
            said.push(format!("Plan: {}", why.short()));
            all.push(Gauge {
                name: "Plan",
                percent: None,
                missing: why.short(),
            });
        }
        Ok(plan) => {
            is_old = plan.is_old(now);
            for ((kind, whole), name) in PLAN_WINDOWS.into_iter().zip(SHORT) {
                let (percent, resets, missing) = match plan.window(kind, now) {
                    WindowNow::Used { percent, resets } => (Some(percent), resets, ""),
                    WindowNow::Over => (None, None, "new"),
                    WindowNow::Unknown => (None, None, NoPlan::Waits.short()),
                };
                let one = Gauge {
                    name,
                    percent,
                    missing,
                };
                said.push(one.said(whole, resets));
                all.push(one);
            }
            said.push(format!(
                "The plan is of the account, from {}",
                text::when(plan.at, now)
            ));
        }
    }
    (all, said.join(". "), is_old)
}

/// In the head of a chat, a pane and the page of an agent. One press opens all of it.
pub fn gauges(app: &mut App, ui: &mut Ui, seat: &Seat) {
    let Some(status) = app.model.status.as_ref() else {
        return;
    };
    let (all, said, is_old) = of(status, &seat.who, text::now());
    let size = vec2(ui.available_width().min(WIDEST), theme::pressable(ui, 32.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let name = format!("Usage of {}. {said}", seat.who);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    draw(ui, rect, (&all, is_old), &response);
    if response.on_hover_text(said.replace(". ", "\n")).clicked() {
        open(app, seat.clone(), ClaudeScreen::Usage);
    }
}

/// How high they are, for a place that is shared out before.
pub fn height(ui: &Ui) -> f32 {
    theme::pressable(ui, 32.0)
}

/// The same in a part of a pane.
pub fn gauges_in(app: &mut App, ui: &mut Ui, place: Rect, seat: &Seat) {
    let builder = UiBuilder::new().id_salt("gauges").max_rect(place);
    gauges(app, &mut ui.new_child(builder), seat);
}

fn draw(ui: &Ui, rect: Rect, (all, is_old): (&[Gauge], bool), response: &Response) {
    if response.hovered() {
        let fill = Palette::of(ui).raised.gamma_multiply(0.6);
        let round = f32::from(theme::RADIUS);
        ui.painter()
            .rect_filled(rect.expand2(vec2(6.0, 0.0)), round, fill);
    }
    kit::focus_ring(ui, response, theme::RADIUS);
    let count = all.len() as f32;
    let width = (rect.width() - GAP * (count - 1.0)) / count;
    let top = rect.center().y - 12.0;
    for (index, gauge) in all.iter().enumerate() {
        let at = pos2(rect.left() + index as f32 * (width + GAP), top);
        gauge.draw(ui, Rect::from_min_size(at, vec2(width, 24.0)), is_old);
    }
}

pub fn open(app: &mut App, seat: Seat, first: ClaudeScreen) {
    match first {
        ClaudeScreen::Servers | ClaudeScreen::Memory => return claude::open(app, seat, first),
        ClaudeScreen::Skills => return skills::open(app, seat),
        _ => {}
    }
    if !app.seat_is_locked(&seat) {
        app.driving.read_again(&seat);
    }
    app.overlay = Some(Overlay::Usage(Box::new(UsageSheet::new(seat, first))));
}

/// Beside the age: whose value it is.
pub fn age(plan: &PlanUse, now: u64) -> String {
    let old = match plan.is_old(now) {
        true => format!(" {}", murmur_proto::OLD_PLAN_NOTE),
        false => String::new(),
    };
    let when = text::when(plan.at, now);
    format!("Claude said so {when}.{old} {}", murmur_proto::PLAN_NOTE)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use murmur_proto::{AccountKind, PlanWindow};

    use super::*;

    #[test]
    fn a_full_bar_has_a_sign_and_not_only_a_colour() {
        assert!(look(79).is_none());
        let (nearly, full) = (look(80).unwrap(), look(100).unwrap());
        assert!(nearly.0 != full.0 && nearly.1 != full.1);
    }

    #[test]
    fn the_age_says_when_a_value_is_old() {
        let plan = PlanUse {
            kind: AccountKind::Plan,
            at: 1,
            windows: vec![PlanWindow::default()],
            ..PlanUse::default()
        };
        let old = murmur_proto::OLD_PLAN_NOTE;
        assert!(!age(&plan, 2).contains(old));
        assert!(age(&plan, murmur_proto::OLD_PLAN + 1).contains(old));
    }

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../murmur-web/page/drive/gauges.js");
        for words in [
            "'5 h'",
            "'7 d'",
            "'Context'",
            "'Plan'",
            "'not known'",
            "'new'",
        ] {
            assert!(page.contains(words), "{words}");
        }
    }
}
