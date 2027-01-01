//! The dialogs of herdr: the list of keys, names, a question before closing, and
//! settings.

use eframe::egui::{Id, Key, Label, Modifiers, RichText, ScrollArea, Ui, vec2};

use super::{
    commands::COMMANDS,
    goto::Goto,
    kept::short_name,
    look::{self, LINE},
    parts::{bit, row, say, takes_slash, word, write},
    spaces::{Marks, Sort},
    states::SpaceInfo,
    tree::Id as PaneId,
};
use crate::{
    app::{App, View},
    icons,
    inbox::{Key as Waits, key_of},
    kit::{self, Button, Field, segmented},
    overlays::{Next, room::What},
    prefs::Layout,
    text::plural,
    theme::{self, Palette},
    top,
    views::{home, places, settings},
};

pub enum Dialog {
    Goto(Goto),
    Keys(Keys),
    Name(Name),
    Close(Close),
    NewSpace,
    Settings,
    /// Something that waits and belongs to no pane.
    Card(Waits),
}

/// The list of all keys, which can also be pressed.
#[derive(Default)]
pub struct Keys {
    query: String,
}

/// Whose name it is.
enum Named {
    Tab(usize),
    Pane(PaneId),
    /// With what the room itself is called.
    Space(String, String),
}

pub struct Name {
    what: Named,
    name: String,
    is_focused: bool,
}

/// Before the arrangement of a workspace is forgotten.
pub struct Close {
    id: String,
    detail: String,
    is_focused: bool,
}

impl Dialog {
    pub fn keys() -> Self {
        Self::Keys(Keys::default())
    }

    pub fn goto() -> Self {
        Self::Goto(Goto::default())
    }

    fn rename(what: Named, name: &str) -> Self {
        Self::Name(Name {
            what,
            name: name.to_owned(),
            is_focused: false,
        })
    }

    pub fn rename_tab(index: usize, name: &str) -> Self {
        Self::rename(Named::Tab(index), name)
    }

    pub fn rename_pane(id: PaneId, name: &str) -> Self {
        Self::rename(Named::Pane(id), name)
    }

    pub fn rename_space(space: &SpaceInfo) -> Self {
        let what = Named::Space(space.id.clone(), space.own.clone());
        Self::rename(what, &space.name)
    }

    pub fn close_space(space: &SpaceInfo, panes: usize) -> Self {
        let panes = plural(panes as u64, "pane", "panes");
        Self::Close(Close {
            id: space.id.clone(),
            detail: format!("{} — {panes}", space.name),
            is_focused: false,
        })
    }

    pub fn width(&self) -> f32 {
        match self {
            Self::Goto(_) => 900.0,
            Self::Keys(_) | Self::Card(_) => 640.0,
            Self::Name(_) | Self::Close(_) | Self::NewSpace => 440.0,
            Self::Settings => 520.0,
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        // What is typed now is no longer for the pane below.
        if !std::mem::replace(&mut app.herdr.has_dialog, true) {
            ui.memory_mut(|memory| {
                if let Some(focused) = memory.focused() {
                    memory.surrender_focus(focused);
                }
            });
            app.typing = false;
        }
        match self {
            Self::Goto(goto) => goto.show(app, ui),
            Self::Keys(keys) => keys.show(app, ui),
            Self::Name(name) => name.show(app, ui),
            Self::Close(close) => close.show(app, ui),
            Self::NewSpace => new_space(app, ui),
            Self::Settings => all_settings(app, ui),
            Self::Card(key) => card(app, ui, key),
        }
    }
}

/// The title of a dialog. Returns whether it is to be closed.
pub fn title(ui: &mut Ui, title: &str) -> bool {
    let p = Palette::of(ui);
    let is_closed = kit::line(ui, theme::pressable(ui, LINE), |ui| {
        kit::right(ui, |ui| {
            let close = word(ui, "× esc", "Close", p.faint).clicked();
            let space = ui.available_rect_before_wrap();
            say(ui, space, &[bit(title, p.accent).bold()]);
            close
        })
    });
    super::look::divider(ui);
    is_closed
}

fn is_pressed(ui: &Ui, modifiers: Modifiers, key: Key) -> bool {
    ui.input_mut(|input| input.consume_key(modifiers, key))
}

impl Keys {
    /// Every line can be pressed, so the list is also a menu.
    fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if title(ui, "keybinds") {
            return Next::Close;
        }
        let p = Palette::of(ui);
        let ch = look::ch(ui);
        let field = "/ filter by command or shortcut";
        let is_asked = !app.typing && takes_slash(ui);
        let field = Field::new("herdr keys", field).show(ui, &mut self.query);
        if is_asked {
            field.request_focus();
        }
        kit::faint(ui, "First ctrl+b, then:");
        let query = self.query.trim().to_lowercase();
        let found: Vec<_> = COMMANDS
            .iter()
            .filter(|command| {
                let mut words = [command.group, command.keys, command.text].into_iter();
                words.any(|word| word.contains(&query))
            })
            .collect();
        if found.is_empty() {
            kit::faint(ui, "no matching keybinds");
            return Next::Stay;
        }
        let height = theme::pressable(ui, 24.0);
        let mut chosen = None;
        let tallest = (ui.ctx().content_rect().height() - 220.0).max(120.0);
        ScrollArea::vertical().max_height(tallest).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut group = "";
            for command in found {
                if command.group != group {
                    group = command.group;
                    ui.add_space(8.0);
                    let (_, place) = ui.allocate_space(vec2(ui.available_width(), LINE));
                    say(ui, place, &[bit(group, p.warn).bold()]);
                }
                let (_, place) = ui.allocate_space(vec2(ui.available_width(), height));
                let id = Id::unique(("herdr command", command.keys));
                let name = format!("{} {}", command.keys, command.text);
                let line = place.shrink2(vec2(ch, 0.0));
                if command.act.is_some() && row(ui, place, id, false, &name).clicked() {
                    chosen.clone_from(&command.act);
                }
                write(ui, line, &[bit(command.keys, p.accent)]);
                let text = line.with_min_x(line.left() + 17.0 * ch);
                write(ui, text, &[bit(command.text, p.text)]);
            }
        });
        match chosen {
            Some(act) => {
                app.herdr_act(act);
                Next::Close
            }
            None => Next::Stay,
        }
    }
}

impl Name {
    fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let called = match self.what {
            Named::Tab(_) => "rename tab",
            Named::Pane(_) => "rename pane",
            Named::Space(..) => "rename workspace",
        };
        if title(ui, called) {
            return Next::Close;
        }
        let is_entered = ui.input(|input| input.key_pressed(Key::Enter));
        // What is marked is copied by the same key.
        let is_cleared = ui.input(|input| {
            let mut events = input.events.iter();
            events.any(|event| matches!(event, eframe::egui::Event::Copy))
        }) || is_pressed(ui, Modifiers::CTRL, Key::C);
        let field = Field::new("herdr name", called).show(ui, &mut self.name);
        let has_marked = eframe::egui::TextEdit::load_state(ui.ctx(), field.id)
            .and_then(|state| state.cursor.char_range())
            .is_some_and(|range| !range.is_empty());
        if !std::mem::replace(&mut self.is_focused, true) {
            field.request_focus();
        }
        if is_cleared && !has_marked {
            self.name.clear();
        }
        if let Named::Space(_, own) = &self.what {
            let about = "Only in this window. The room itself is still called";
            kit::note(ui, format!("{about} {own}."));
        }
        let mut next = Next::Stay;
        ui.horizontal_wrapped(|ui| {
            if ui.add(Button::new("↵ save").primary()).clicked() || is_entered {
                self.save(app);
                next = Next::Close;
            }
            if ui.add(Button::new("^c clear")).clicked() {
                self.name.clear();
                self.is_focused = false;
            }
            if ui.add(Button::new("esc cancel")).clicked() {
                next = Next::Close;
            }
        });
        next
    }

    fn save(&self, app: &mut App) {
        let name = short_name(&self.name);
        match &self.what {
            Named::Tab(index) => {
                if let Some(tab) = app.space().tabs.get_mut(*index) {
                    tab.name = name;
                }
            }
            Named::Pane(id) => app.tab().root.change(*id, |pane| pane.name = name),
            Named::Space(id, own) => {
                let is_own = name == *own;
                app.name_space(id, if is_own { String::new() } else { name });
            }
        }
    }
}

impl Close {
    fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if title(ui, "Close workspace?") {
            return Next::Close;
        }
        let detail = RichText::new(&self.detail).font(look::bold());
        ui.add(Label::new(detail).wrap());
        kit::note(
            ui,
            "This closes its tabs and panes here and starts with a new one. The room and its \
             agents go on.",
        );
        let mut next = Next::Stay;
        ui.horizontal_wrapped(|ui| {
            let sure = ui.add(Button::new("↵ confirm").primary());
            if !std::mem::replace(&mut self.is_focused, true) {
                sure.request_focus();
            }
            if sure.clicked() {
                app.close_space(&self.id);
                next = Next::Close;
            }
            if ui.add(Button::new("esc cancel")).clicked() {
                next = Next::Close;
            }
        });
        next
    }
}

/// A workspace is a room, and those are made here or come by an invitation.
fn new_space(app: &mut App, ui: &mut Ui) -> Next {
    if title(ui, "new workspace") {
        return Next::Close;
    }
    kit::note(
        ui,
        "A workspace is a room of murmur. Make a new room, or accept an invitation. It then \
         appears in the list by itself.",
    );
    let mut next = Next::Stay;
    ui.horizontal_wrapped(|ui| {
        let create = Button::new("New room").icon(icons::PLUS);
        if ui.add(create.blocked(app.model.blocked())).clicked() {
            app.edit_room(What::Create);
        }
        places::accept(app, ui);
        if ui.add(Button::new("esc cancel")).clicked() {
            next = Next::Close;
        }
    });
    next
}

fn all_settings(app: &mut App, ui: &mut Ui) -> Next {
    if title(ui, "settings") {
        return Next::Close;
    }
    settings::window(app, ui);
    super::look::divider(ui);
    let name = |ui: &mut Ui, name| {
        kit::text(ui, name, theme::medium(theme::BODY), None);
    };
    kit::controls(ui, |ui| {
        name(ui, "Indicators");
        let options = [(Marks::Dots, "dots ● ○"), (Marks::Symbols, "symbols × ✓")];
        if let Some(marks) = segmented(ui, &options, Some(app.herdr.spaces.marks)) {
            app.herdr.spaces.marks = marks;
        }
    });
    kit::controls(ui, |ui| {
        name(ui, "Agents");
        let options = [
            (Sort::Grouped, Sort::Grouped.word()),
            (Sort::Priority, Sort::Priority.word()),
        ];
        if let Some(sort) = segmented(ui, &options, Some(app.herdr.spaces.sort)) {
            app.herdr.spaces.sort = sort;
        }
    });
    let all = Button::new("All settings of murmur").icon(icons::GEAR);
    if ui.add(all).clicked() {
        app.set_layout(Layout::Murmur);
        app.go(View::Settings);
        return Next::Close;
    }
    // Those of the other layout are not for here.
    match app.prefs.layout {
        Layout::Herdr => Next::Stay,
        Layout::Murmur => Next::Close,
    }
}

fn card(app: &mut App, ui: &mut Ui, key: &Waits) -> Next {
    let open = app.inbox.open();
    let Some(entry) = open.iter().find(|entry| key_of(entry) == *key) else {
        return Next::Close;
    };
    if title(ui, &top::title(app, entry)) {
        return Next::Close;
    }
    let tallest = (ui.ctx().content_rect().height() - 160.0).max(120.0);
    ScrollArea::vertical().max_height(tallest).show(ui, |ui| {
        ui.set_width(ui.available_width() - 6.0);
        home::card(app, ui, entry, false);
    });
    Next::Stay
}
