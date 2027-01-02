//! The fields for a new agent, and what happens when it starts.

use eframe::egui::{Id, Role, Ui, WidgetInfo};
use murmur_proto::{ADD_CLAUDE, MachineInfo, ProjectRef, StartFolder, StartPlace, WorkRole};

use super::{
    new_agent::NewAgent,
    new_agent_allow::Allow,
    new_agent_asks::{base_name, sentence},
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Checked, Refused, Row, Select},
    text::one_line,
    theme::{self, Tone},
    views::{fields::setting, tuning},
};

/// Folders that are shown without asking for more.
const RECENT: usize = 3;

impl NewAgent {
    pub(super) fn form(&mut self, app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
        let Some(place) = self.place.clone() else {
            return;
        };
        if self.name.is_empty() && !self.is_named {
            self.propose_name(app);
        }
        self.window_part(ui, machine, &place);
        self.folder_part(app, ui, &place);
        // murmur gives a lead its name and role.
        if self.leads.is_none() {
            let refused = self.checked(app).err();
            let refused = refused.as_ref().map(Refused::from);
            let who = match self.name.trim() {
                "" => "it",
                name => name,
            };
            let help = format!("Others write to {who}@{}.", machine.name);
            let field = Checked::new("start name", "Name")
                .help(Some(&help))
                .refused(refused.as_ref())
                .show(ui, &mut self.name);
            self.is_named |= field.changed();
        }
        self.more(app, ui);
        ui.add_space(8.0);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for line in self.what_happens(machine, &place) {
                checked_line(ui, &line);
            }
        });
        if self.needs_yes() {
            self.yes_part(ui, machine);
        }
        if self.wish.is_none() && self.leads.is_none() {
            let add = Button::new(ADD_CLAUDE).small();
            if ui.add(add.blocked(app.model.blocked())).clicked() {
                app.choose_members_of(machine.name.clone());
            }
        }
    }

    fn folder_part(&mut self, app: &mut App, ui: &mut Ui, place: &StartPlace) {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            kit::text(ui, "Folder", theme::medium(theme::BODY), None);
            let mut known: Vec<_> = place.recent.iter().take(RECENT).cloned().collect();
            let other = self.folder.as_ref();
            let other = other.filter(|path| !known.iter().any(|one| one.path == **path));
            if let Some(path) = other {
                let more = place.recent.iter().find(|one| one.path == *path).cloned();
                known.truncate(RECENT - 1);
                let new = StartFolder {
                    path: path.clone(),
                    name: base_name(path).to_owned(),
                    trusted: true,
                    allowed: self.allow.folder.is_none(),
                };
                known.insert(0, more.unwrap_or(new));
            }
            for folder in known {
                self.folder_row(app, ui, place, Some(&folder));
            }
            self.folder_row(app, ui, place, None);
            let browse = Button::new("Choose another folder").icon(icons::FOLDER);
            if ui.add(browse).clicked() {
                self.browse(app, None, false);
            }
        });
    }

    fn folder_row(
        &mut self,
        app: &App,
        ui: &mut Ui,
        place: &StartPlace,
        folder: Option<&StartFolder>,
    ) {
        let is_on = self.folder.as_deref() == folder.map(|one| one.path.as_str());
        let title = folder.map_or("No project".into(), |one| one_line(&one.name, 80));
        let about = match folder {
            Some(one) => homely(place, &one.path),
            None => "murmur's own folder. Enough for questions.".into(),
        };
        let (more, tone) = match folder {
            Some(one) if !one.allowed => ("Not allowed yet", Tone::Warn),
            Some(_) if is_on && self.create => ("murmur makes it", Tone::Plain),
            Some(one) if !one.trusted => ("Claude asks there if you trust it", Tone::Plain),
            _ => ("", Tone::Plain),
        };
        let small = theme::regular(theme::SMALL);
        let lines = if more.is_empty() { 1.0 } else { 2.0 };
        let row = Row {
            id: Id::unique(("start folder", folder.map(|one| &one.path))),
            height: 34.0 + 18.0 * lines,
            selected: is_on,
            bleed: kit::PADDING,
            name: &format!("{title}, {about}, {more}"),
        };
        let pressed = plain_row(ui, &row, |ui| {
            let (glyph, tone_of_it) = match is_on {
                true => (icons::CHECK_CIRCLE, Tone::Accent),
                false => (icons::FOLDER, Tone::Plain),
            };
            kit::icon(ui, glyph, theme::ICON_LIST, tone_of_it);
            two_lines(ui, 20.0 + 18.0 * lines, |ui| {
                kit::text(ui, &title, theme::medium(theme::BODY), None);
                kit::text(ui, &about, small.clone(), Some(Tone::Plain));
                if !more.is_empty() {
                    kit::text(ui, more, small, Some(tone));
                }
            });
        });
        if pressed {
            match folder {
                Some(one) if !one.allowed => {
                    self.choose(app, Some(one.path.clone()), false);
                    self.allow = Allow::of(Some(one.path.clone()));
                }
                one => self.choose(app, one.map(|one| one.path.clone()), false),
            }
        }
    }

    /// Both ways are seen at once, with what each means.
    fn window_part(&mut self, ui: &mut Ui, machine: &MachineInfo, place: &StartPlace) {
        let name = &machine.name;
        let in_window = match &place.no_window {
            Some(none) => sentence(&none.message),
            None => format!("You can watch it and type to it on {name}."),
        };
        let behind = match place.background {
            true => "You see it only in murmur. You can open its window later.".to_owned(),
            false => format!("{name} cannot run an agent without a window."),
        };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            kit::text(ui, "How it runs", theme::medium(theme::BODY), None);
            let ways = [
                (true, icons::DESKTOP, in_window, place.no_window.is_none()),
                (false, icons::ROBOT, behind, place.background),
            ];
            for (window, own, about, can) in ways {
                let title = match window {
                    true => "In a window",
                    false => "In the background",
                };
                let is_on = self.window == window;
                let row = Row {
                    id: Id::unique(("start way", window)),
                    height: 52.0,
                    selected: is_on,
                    bleed: kit::PADDING,
                    name: &format!("{title}, {about}"),
                };
                let pressed = ui.add_enabled_ui(can || is_on, |ui| {
                    plain_row(ui, &row, |ui| {
                        let (glyph, tone) = match is_on {
                            true => (icons::CHECK_CIRCLE, Tone::Accent),
                            false => (own, Tone::Plain),
                        };
                        kit::icon(ui, glyph, theme::ICON_LIST, tone);
                        two_lines(ui, 38.0, |ui| {
                            kit::text(ui, title, theme::medium(theme::BODY), None);
                            let small = theme::regular(theme::SMALL);
                            kit::text(ui, &about, small, Some(Tone::Plain));
                        });
                    })
                });
                if pressed.inner && can {
                    self.window = window;
                }
            }
        });
    }

    fn more(&mut self, app: &mut App, ui: &mut Ui) {
        let mut chosen: Vec<String> = self.roles.iter().map(|role| role.word().into()).collect();
        chosen.extend(self.project.iter().map(|project| project.key.clone()));
        let model = one_line(&self.model.tune.words(), 40);
        chosen.extend((!model.is_empty()).then_some(model));
        let about = match chosen.is_empty() {
            true => "You can also choose them later".to_owned(),
            false => chosen.join(" · "),
        };
        let title = match self.leads {
            Some(_) => "Model and effort",
            None => "Roles, project, model and effort",
        };
        let row = Row {
            id: Id::unique("start more"),
            height: 48.0,
            selected: false,
            bleed: kit::PADDING,
            name: &format!("{title}, {about}"),
        };
        let is_more = self.is_more;
        let pressed = plain_row(ui, &row, |ui| {
            let glyph = match is_more {
                true => icons::CARET_DOWN,
                false => icons::CARET_RIGHT,
            };
            kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
            two_lines(ui, 38.0, |ui| {
                kit::text(ui, title, theme::medium(theme::BODY), None);
                let small = theme::regular(theme::SMALL);
                kit::text(ui, &about, small, Some(Tone::Plain));
            });
        });
        self.is_more ^= pressed;
        if !self.is_more {
            return;
        }
        kit::indented(ui, 32.0, |ui| {
            if self.leads.is_none() {
                let mut names = WorkRole::ALL.map(WorkRole::word);
                if !theme::is_small(ui) {
                    // They are put from the right there.
                    names.reverse();
                }
                let own: Vec<_> = self.roles.iter().map(|role| role.word()).collect();
                let blocked = app.model.blocked();
                let pressed = setting(ui, "Roles", "What it does with tasks.", |ui| {
                    ui.horizontal(|ui| kit::role_choice(ui, "the new agent", &names, &own, blocked))
                        .inner
                });
                if let Some((name, is_on)) = pressed {
                    let before = std::mem::take(&mut self.roles);
                    let wanted = |role: &WorkRole| match role.word() == name {
                        true => is_on,
                        false => before.contains(role),
                    };
                    self.roles = WorkRole::ALL.into_iter().filter(wanted).collect();
                }
                self.projects(app, ui);
            }
            let asks = tuning::Lists {
                id: "start",
                usual: "What this room has set for new agents.",
                blocked: None,
            };
            tuning::lists(ui, &asks, &mut self.model);
        });
    }

    fn projects(&mut self, app: &App, ui: &mut Ui) {
        let status = app.model.status.as_ref();
        if status.is_none_or(|status| status.plane.is_none()) {
            return;
        }
        let known = app.loaded.projects();
        let all: Vec<_> = known
            .and_then(|known| known.as_ref().ok())
            .into_iter()
            .flatten()
            .filter(|one| one.writes)
            .collect();
        let none = ("No project".to_owned(), "It then gets no tasks.".to_owned());
        let options = all
            .iter()
            .map(|one| (one.key.clone(), one_line(&one.name, 80)));
        let options: Vec<_> = std::iter::once(none).chain(options).collect();
        let key = self.project.as_ref().map(|one| one.key.clone());
        let now = match &key {
            None => Some(0),
            Some(key) => all.iter().position(|one| one.key == *key).map(|at| at + 1),
        };
        let word = key.as_deref().unwrap_or("No project");
        let chosen = setting(ui, "Project", "It gets tasks from it.", |ui| {
            let select = Select {
                id: "start project",
                name: &format!("Project of the new agent: {word}"),
                word,
                blocked: known.is_none().then_some("Asking Plane for the projects"),
            };
            select.show(ui, &options, now)
        });
        if let Some(chosen) = chosen {
            let project = chosen.checked_sub(1).and_then(|at| all.get(at));
            self.project = project.map(|one| ProjectRef {
                id: one.id.clone(),
                key: one.key.clone(),
                review: one.review.clone(),
            });
        }
    }

    /// Said before the button that does it.
    fn what_happens(&self, machine: &MachineInfo, place: &StartPlace) -> Vec<String> {
        let folder = self.folder.as_deref();
        let known = place.recent.iter().find(|one| Some(&*one.path) == folder);
        let at = match folder {
            Some(path) => homely(place, path),
            None => "a folder of murmur's own".into(),
        };
        let how = match self.window {
            true => "in a window",
            false => "in the background",
        };
        let on = &machine.name;
        let mut lines = vec![format!("Claude starts {how} on {on}, in {at}.")];
        if folder.is_some() && (self.create || known.is_none_or(|one| !one.trusted)) {
            lines.push(
                "If Claude asks in its window whether you trust the folder, answer there.".into(),
            );
        }
        if let Some(leads) = &self.leads {
            lines.push(
                "It leads this room from then on. It gets a summary of what was going on.".into(),
            );
            if let Some(old) = &leads.removes {
                lines.push(format!(
                    "{old} leaves the room as soon as the new lead starts."
                ));
            }
        }
        lines.push("It has your rights there, and uses your Claude account.".into());
        lines
    }
}

/// The home folder is long and says nothing.
pub(super) fn homely(place: &StartPlace, path: &str) -> String {
    let inside = path.strip_prefix(&place.home).filter(|rest| {
        !place.home.is_empty() && (rest.is_empty() || rest.starts_with(['/', '\\']))
    });
    match inside {
        Some(rest) => one_line(&format!("~{rest}"), 120),
        None => one_line(path, 120),
    }
}

/// Something that is so, or will be, with a check before it.
pub(super) fn checked_line(ui: &mut Ui, words: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.vertical(|ui| {
            ui.set_width(theme::ICON);
            ui.add_space(3.0);
            kit::icon(ui, icons::CHECK, theme::ICON, Tone::Plain);
        });
        kit::note(ui, words);
    });
}

/// Lines of one row, in the middle of its height.
pub(super) fn two_lines(ui: &mut Ui, height: f32, contents: impl FnOnce(&mut Ui)) {
    let down = eframe::egui::Layout::top_down(eframe::egui::Align::Min);
    ui.with_layout(down, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.add_space(((ui.available_height() - height) / 2.0).max(0.0));
        contents(ui);
    });
}

/// A row that is chosen or opened. What is chosen has a sign, not a colour behind it.
pub(super) fn plain_row(ui: &mut Ui, row: &Row<'_>, contents: impl FnOnce(&mut Ui)) -> bool {
    let flat = Row {
        selected: false,
        ..*row
    };
    let response = kit::row(ui, &flat, contents);
    response.widget_info(|| WidgetInfo::selected(Role::ListItem, true, row.selected, row.name));
    response.clicked()
}
