//! The controls that several screens share, at the widths of the page's pictures.

use eframe::egui::{Theme, UiBuilder, Vec2, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};
use murmur_window::gallery::Gallery;

use super::Shots;

const SIZES: [(f32, f32); 3] = [(390.0, 844.0), (700.0, 900.0), (1280.0, 800.0)];

type Stage = Harness<'static, Option<Gallery>>;

fn settle(stage: &mut Stage) {
    // A jump scrolls for a moment.
    for _ in 0..40 {
        stage.step();
    }
}

fn press(stage: &mut Stage, role: Role, name: &str) {
    stage.get_by_role_and_label(role, name).click();
    settle(stage);
}

fn open(size: (f32, f32), theme: Theme) -> Stage {
    let builder = Harness::builder().with_size(Vec2::from(size));
    let mut stage = builder.with_pixels_per_point(1.5).wgpu().build_ui_state(
        |ui, gallery: &mut Option<Gallery>| {
            let gallery = gallery.get_or_insert_with(|| Gallery::new(ui.ctx()));
            let all = ui.ctx().content_rect();
            let fill = ui.visuals().panel_fill;
            ui.painter().rect_filled(all, 0.0, fill);
            let edge = if all.width() < 600.0 { 12.0 } else { 24.0 };
            let place = all.shrink(edge);
            gallery.ui(&mut ui.new_child(UiBuilder::new().max_rect(place)));
        },
        None,
    );
    stage.ctx.set_theme(theme);
    settle(&mut stage);
    stage
}

pub fn all(shots: &Shots) {
    for size in SIZES {
        for (look, theme) in [("dark", Theme::Dark), ("light", Theme::Light)] {
            let mut stage = open(size, theme);
            let save = |stage: &mut Stage, name: &str| {
                let name = format!("gallery-{name}-{}-{look}", size.0);
                let image = stage.render().unwrap();
                image.save(shots.0.join(format!("{name}.png"))).unwrap();
                println!("{name}");
            };
            save(&mut stage, "about");
            press(&mut stage, Role::Button, "Edit Rules");
            save(&mut stage, "edit");
            press(&mut stage, Role::Button, "Cancel");
            for part in ["Agents of a project", "Name", "Tasks", "Versions"] {
                press(&mut stage, Role::Tab, part);
                save(&mut stage, &part.to_lowercase().replace(' ', "-"));
            }
            for (button, name) in [("Change", "ask"), ("Leave", "leave")] {
                press(&mut stage, Role::Button, button);
                save(&mut stage, name);
                stage
                    .get_all_by_role_and_label(Role::Button, "Not now")
                    .last()
                    .unwrap()
                    .click();
                settle(&mut stage);
            }
            press(&mut stage, Role::Button, "More for @shop");
            save(&mut stage, "menu");
            press(&mut stage, Role::MenuItem, "Remove conversation");
            save(&mut stage, "undo");
        }
    }
}
