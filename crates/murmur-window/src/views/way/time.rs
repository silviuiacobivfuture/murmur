//! Where the time of a project went, and its one largest loss. All of it is about tasks,
//! and none about an agent.

use eframe::egui::{Ui, vec2};
use murmur_proto::{FLOW_DAYS, FlowTime, ProjectFlow, SpentOn, long};

use super::APART;
use crate::{
    icons, kit,
    text::plural,
    theme::{self, Palette, Tone},
};

const BAR: f32 = 10.0;

pub fn show(ui: &mut Ui, flow: &ProjectFlow) {
    let Some(time) = &flow.time else {
        return;
    };
    kit::section_title(ui, "Where the time went", |_| {});
    let tasks = plural(time.tasks as u64, "task", "tasks");
    kit::small(ui, format!("{tasks} of the last {FLOW_DAYS} days"));
    if let Some(loss) = &time.loss {
        kit::block(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                kit::icon(ui, icons::HOURGLASS, theme::ICON_LIST, Tone::Warn);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    kit::text(ui, "The largest loss", theme::bold(theme::BODY), None);
                    let words = format!("{} That is {} of 100 parts.", loss.words, loss.percent);
                    kit::note(ui, words);
                    kit::small(ui, &loss.fix);
                });
            });
        });
    }
    parts(ui, time);
    ui.add_space(APART);
}

fn parts(ui: &mut Ui, time: &FlowTime) {
    let most = SpentOn::ALL.into_iter().map(|on| time.spent.on(on)).max();
    let most = most.unwrap_or(0).max(1);
    ui.spacing_mut().item_spacing.y = 6.0;
    for on in SpentOn::ALL {
        let spent = time.spent.on(on);
        kit::labelled_in(ui, 120.0, on.word(), |ui| {
            let room = (ui.available_width() - 110.0).clamp(40.0, 320.0);
            let part = (spent as f64 / most as f64) as f32;
            let size = vec2((room * part).max(2.0), BAR);
            let (rect, _) = ui.allocate_exact_size(size, eframe::egui::Sense::hover());
            let p = Palette::of(ui);
            let color = if on == SpentOn::Work {
                p.accent
            } else {
                p.faint
            };
            ui.painter().rect_filled(rect, 3.0, color);
            let words = if spent == 0 {
                "None".into()
            } else {
                long(spent)
            };
            kit::text(ui, words, theme::medium(theme::SMALL), None);
        });
    }
}
