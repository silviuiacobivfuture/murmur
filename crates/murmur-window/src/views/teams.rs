//! Named groups of agents: all of them, and the templates to begin with. Each
//! team has a page, see `team_page.rs`.

use eframe::egui::{Align, FontId, Id, Label, Layout, RichText, Ui, Vec2, text::LayoutJob};
use murmur_core::Recipient;
use murmur_proto::{Request, TeamAsk, TeamInfo, TemplateInfo};

use super::{home, team_page};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Row, icon_button_if, row},
    manage::Manage,
    overlays::{Overlay, ask_first::AskFirst, team::TeamEdit},
    text,
    theme::{self, Palette, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let open = app.managing.team();
    if let Some(team) = status.teams.iter().find(|team| Some(&team.name) == open) {
        return team_page::show(app, ui, &status, team);
    }
    let about = match status.teams.len() {
        0 => String::new(),
        count => text::plural(count as u64, "team", "teams"),
    };
    let small = theme::is_small(ui);
    super::header(app, ui, "Teams", &about, |app, ui| {
        let mut new = Button::new("New team").icon(icons::PLUS).primary();
        if small {
            new = new.icon_only().tip("New team");
        }
        if ui.add(new.blocked(app.model.blocked())).clicked() {
            app.overlay = Some(Overlay::Team(TeamEdit::new(None)));
        }
    });
    super::parts(app, ui, false);
    kit::column(ui, "teams", f32::INFINITY, |ui| {
        if status.teams.is_empty() {
            kit::empty(
                ui,
                icons::USERS_THREE,
                "No teams yet",
                "A team is a few agents with one purpose. A message to @team reaches all of them. \
                 Start with a template, or with \"New team\".",
            );
        }
        cards(app, ui, &status.teams);
        templates(app, ui);
        ui.add_space(home::AFTER);
    });
}

fn cards(app: &mut App, ui: &mut Ui, teams: &[TeamInfo]) {
    const LEAST: f32 = 460.0;
    const GAP: f32 = 16.0;
    let all = ui.available_width();
    let count = ((all + GAP) / (LEAST + GAP)).floor().max(1.0);
    let width = (all - GAP * (count - 1.0)) / count;
    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
    for teams in teams.chunks(count as usize) {
        ui.horizontal_top(|ui| {
            // Those beside each other are equally high.
            let made: Vec<_> = teams
                .iter()
                .map(|team| words(app, ui, team, width))
                .collect();
            let height = made.iter().map(Words::height).fold(0.0, f32::max);
            for (team, words) in teams.iter().zip(made) {
                let down = Layout::top_down(Align::Min);
                ui.allocate_ui_with_layout(Vec2::new(width, 0.0), down, |ui| {
                    ui.set_width(width);
                    card(app, ui, team, words, height);
                });
            }
        });
    }
}

/// The lines of a card, laid out to know how high it gets.
struct Words {
    about: std::sync::Arc<eframe::egui::Galley>,
    members: std::sync::Arc<eframe::egui::Galley>,
}

const TITLE: f32 = 22.0;
const BETWEEN: f32 = 3.0;

impl Words {
    fn height(&self) -> f32 {
        TITLE + self.about.size().y + self.members.size().y + 2.0 * BETWEEN
    }
}

fn words(app: &App, ui: &Ui, team: &TeamInfo, width: f32) -> Words {
    let p = Palette::of(ui);
    let font = theme::regular(theme::SMALL);
    let space = width - 32.0 - theme::ICON_CARD - 8.0;
    let lay = |words: String, font: FontId, color| {
        let mut job = LayoutJob::simple(words, font, color, space);
        job.wrap.max_rows = 2;
        ui.painter().layout_job(job)
    };
    let purpose = team.settings.as_ref().map(|now| now.purpose.text.as_str());
    let about = match text::one_line(purpose.unwrap_or_default(), 200) {
        about if about.is_empty() => "No purpose yet".into(),
        about => about,
    };
    let members: Vec<_> = team
        .members
        .iter()
        .map(|who| app.model.words(who))
        .collect();
    Words {
        about: lay(about, font.clone(), p.soft),
        members: lay(members.join(", "), font, p.faint),
    }
}

fn card(app: &mut App, ui: &mut Ui, team: &TeamInfo, words: Words, height: f32) {
    let to = Recipient::Team(team.name.clone());
    let count = text::plural(team.members.len() as u64, "agent", "agents");
    let line = kit::CardRow {
        id: Id::unique(("team", &team.name)),
        height,
        name: &format!("Open {to}, {count}"),
        blocked: None,
    };
    let opened = line.show(ui, |ui| {
        ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            kit::icon(ui, icons::USERS_THREE, theme::ICON_CARD, Tone::Plain);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = BETWEEN;
                kit::line(ui, TITLE, |ui| {
                    kit::heading(ui, &to.to_string());
                    kit::faint(ui, count.as_str());
                });
                ui.add(Label::new(words.about).selectable(false));
                ui.add(Label::new(words.members).selectable(false));
            });
        });
    });
    super::overview::drop_target(app, ui, opened.rect, &to);
    if opened.clicked() {
        app.open_team(team.name.clone());
    }
}

fn templates(app: &mut App, ui: &mut Ui) {
    let all = app.loaded.templates().to_vec();
    if all.is_empty() {
        return;
    }
    ui.spacing_mut().item_spacing = Vec2::splat(8.0);
    home::part(ui, "Start from a template", |_| {});
    kit::card_of_rows(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (index, info) in all.iter().enumerate() {
            if index > 0 {
                kit::divider(ui);
            }
            template(app, ui, info);
        }
    });
}

fn template(app: &mut App, ui: &mut Ui, info: &TemplateInfo) {
    let name = &info.template.name;
    let about = text::one_line(&text::clean(&info.template.about), 200);
    ui.horizontal(|ui| {
        ui.set_height(58.0);
        kit::right(ui, |ui| {
            if !info.built_in {
                let label = format!("Delete the template {name}");
                let blocked = app.model.blocked();
                if icon_button_if(ui, icons::TRASH, &label, blocked).clicked() {
                    app.overlay = Some(Overlay::AskFirst(Box::new(deleting(name))));
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let line = Row {
                    id: Id::unique(("template", name)),
                    height: 58.0,
                    selected: false,
                    bleed: 8.0,
                    name: &format!("New team from {name}: {about}"),
                };
                let pressed = row(ui, &line, |ui| {
                    kit::icon(ui, icons::FILE, theme::ICON_LIST, Tone::Plain);
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add_space(10.0);
                        kit::text(ui, name.as_str(), theme::medium(theme::BODY), None);
                        let words = RichText::new(&about).font(theme::regular(theme::SMALL));
                        let color = Palette::of(ui).soft;
                        ui.add(Label::new(words.color(color)).truncate());
                    });
                });
                if pressed.clicked() {
                    let edit = TeamEdit::from_template(name.clone(), app);
                    app.overlay = Some(Overlay::Team(edit));
                }
            });
        });
    });
}

fn deleting(name: &murmur_core::Label) -> AskFirst {
    let name = name.clone();
    AskFirst {
        rest: Some("teams that began with it."),
        ..AskFirst::new(
            format!("Delete the template {name}?"),
            "Delete",
            Manage::DeleteTemplate(name.clone()).into(),
            Request::Team(TeamAsk::DeleteTemplate { name }),
        )
    }
}
