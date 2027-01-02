//! Small facts in one line, each with its icon. Where there is no room for all, the last
//! ones are cut first, and the first ones only if nothing else is left.

use std::sync::Arc;

use eframe::egui::{Color32, Galley, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};

use super::whose::cut;
use crate::{
    icons,
    looks::{Who, Whose},
    theme::{self, Palette},
};

/// Between an icon and its word.
const NEAR: f32 = 4.0;
const GAP: f32 = 10.0;
/// Less than this of a word says nothing.
const LEAST: f32 = 26.0;
const HEIGHT: f32 = 18.0;

pub struct Fact {
    pub icon: Option<&'static str>,
    pub word: String,
    /// The one fact with a colour: whose it is.
    whose: Option<Whose>,
}

impl Fact {
    pub fn new(icon: &'static str, word: impl Into<String>) -> Self {
        Self {
            icon: Some(icon),
            word: word.into(),
            whose: None,
        }
    }

    /// The other person that an agent belongs to.
    pub fn owner(who: &Who) -> Option<Self> {
        let person = who.person.as_ref()?;
        Some(Self {
            whose: Some(Whose::Guest),
            ..Self::new(icons::USER, person)
        })
    }

    fn color(&self, ui: &Ui) -> Color32 {
        let p = Palette::of(ui);
        self.whose.map_or(p.soft, |whose| whose.color(&p))
    }

    pub fn word(word: impl Into<String>) -> Self {
        Self {
            icon: None,
            word: word.into(),
            whose: None,
        }
    }
}

fn icon(ui: &Ui, fact: &Fact) -> Option<Arc<Galley>> {
    let color = fact.color(ui);
    let font = theme::icon(theme::ICON_SMALL);
    fact.icon
        .map(|icon| cut(ui, icon, &font, color, f32::INFINITY))
}

fn word(ui: &Ui, fact: &Fact, width: f32) -> Arc<Galley> {
    let font = theme::regular(theme::SMALL);
    cut(ui, &fact.word, &font, fact.color(ui), width)
}

fn icon_width(ui: &Ui, fact: &Fact) -> f32 {
    icon(ui, fact).map_or(0.0, |icon| icon.size().x + NEAR)
}

/// What they take in full.
pub fn facts_width(ui: &Ui, all: &[Fact]) -> f32 {
    let each = all
        .iter()
        .map(|fact| icon_width(ui, fact) + word(ui, fact, f32::INFINITY).size().x);
    each.sum::<f32>() + GAP * all.len().saturating_sub(1) as f32
}

/// The width of each word. `firm` ones come first and share what there is, the others
/// get what is left, the earlier ones first.
fn widths(whole: &[f32], icons: &[f32], firm: usize, room: f32) -> Vec<f32> {
    let firm = firm.min(whole.len());
    let fixed = icons[..firm].iter().sum::<f32>() + GAP * firm.saturating_sub(1) as f32;
    let mut left = (room - fixed).max(0.0);
    let mut widths = vec![0.0; whole.len()];
    // The shorter ones take what they need, and the longer ones share the rest.
    let mut order: Vec<usize> = (0..firm).collect();
    order.sort_by(|one, other| whole[*one].total_cmp(&whole[*other]));
    for (place, index) in order.into_iter().enumerate() {
        let share = left / (firm - place) as f32;
        widths[index] = whole[index].min(share);
        left -= widths[index];
    }
    for index in firm..whole.len() {
        left -= GAP + icons[index];
        let width = whole[index].min(left);
        if width < whole[index].min(LEAST) {
            break;
        }
        widths[index] = width;
        left -= width;
    }
    widths
}

/// Shows them, of which the first `firm` ones stay as long as possible. All of them in
/// full are the name for screen readers.
pub fn facts(ui: &mut Ui, all: &[Fact], firm: usize) -> Response {
    let whole: Vec<_> = all
        .iter()
        .map(|fact| word(ui, fact, f32::INFINITY).size().x)
        .collect();
    let icons: Vec<_> = all.iter().map(|fact| icon_width(ui, fact)).collect();
    let widths = widths(&whole, &icons, firm, ui.available_width());
    let shown = all.iter().zip(&widths).filter(|(_, width)| **width > 0.0);
    let parts: Vec<_> = shown
        .map(|(fact, width)| (icon(ui, fact), word(ui, fact, width.ceil())))
        .collect();
    let size = |galley: &Arc<Galley>| galley.size().x;
    let taken = parts
        .iter()
        .map(|(icon, word)| icon.as_ref().map_or(0.0, |icon| size(icon) + NEAR) + size(word));
    let taken = taken.sum::<f32>() + GAP * parts.len().saturating_sub(1) as f32;
    let (rect, response) = ui.allocate_exact_size(vec2(taken, HEIGHT), Sense::hover());
    let words: Vec<_> = all.iter().map(|fact| fact.word.as_str()).collect();
    let words = words.join(", ");
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &words));
    let color = Palette::of(ui).soft;
    let mut left = rect.left();
    for (icon, word) in parts {
        for (galley, after) in icon
            .map(|icon| (icon, NEAR))
            .into_iter()
            .chain([(word, GAP)])
        {
            let at = pos2(left, rect.center().y - galley.size().y / 2.0);
            left += size(&galley) + after;
            ui.painter().galley(at, galley, color);
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_fact_is_cut_first_and_the_firm_ones_last() {
        let whole = [60.0, 40.0, 50.0, 80.0];
        let icons = [0.0; 4];
        let fits = |room| widths(&whole, &icons, 2, room);
        assert_eq!(fits(300.0), whole);
        assert_eq!(fits(240.0), [60.0, 40.0, 50.0, 60.0]);
        assert_eq!(fits(180.0), [60.0, 40.0, 50.0, 0.0]);
        assert_eq!(fits(160.0), [60.0, 40.0, 40.0, 0.0]);
        assert_eq!(fits(110.0), [60.0, 40.0, 0.0, 0.0]);
        // The shorter one of these keeps all of it.
        assert_eq!(fits(100.0), [50.0, 40.0, 0.0, 0.0]);
        assert_eq!(fits(50.0), [20.0, 20.0, 0.0, 0.0]);
    }
}
