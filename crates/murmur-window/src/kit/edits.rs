//! Values that are changed where they are shown, and fields that check what is
//! typed while it is typed.

use eframe::egui::{Align, Id, Key, Layout, Modifiers, Response, RichText, Ui, accesskit, vec2};

use super::{Button, Field, Refused, details, faint, icon, line, right, text};
use crate::{
    icons,
    theme::{self, Palette, Tone},
};

/// A field with its name above, and below it what is wrong, why, and a proposal.
/// What was typed always stays.
pub struct Checked<'a> {
    id: Id,
    label: &'a str,
    hint: &'a str,
    help: Option<&'a str>,
    secret: bool,
    refused: Option<&'a Refused>,
}

impl<'a> Checked<'a> {
    pub fn new(id: impl std::hash::Hash + std::fmt::Debug, label: &'a str) -> Self {
        Self {
            id: Id::unique(("checked", id)),
            label,
            hint: "",
            help: None,
            secret: false,
            refused: None,
        }
    }

    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    /// Shown while nothing is wrong.
    pub fn help(mut self, help: Option<&'a str>) -> Self {
        self.help = help;
        self
    }

    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    pub fn refused(mut self, refused: Option<&'a Refused>) -> Self {
        self.refused = refused;
        self
    }

    /// Returns the response of the field itself.
    pub fn show(self, ui: &mut Ui, typed: &mut String) -> Response {
        // An empty field is not yet a mistake.
        let is_wrong = self.refused.is_some() && !typed.trim().is_empty();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            text(ui, self.label, theme::medium(theme::SMALL), None);
            let mut field = Field::new(self.id, self.hint).named(self.label);
            if self.secret {
                field = field.secret();
            }
            let response = field.wrong(is_wrong).show(ui, typed);
            ui.ctx().accesskit_node_builder(response.id, |node| {
                if is_wrong {
                    node.set_invalid(accesskit::Invalid::True);
                }
                match self.refused {
                    Some(refused) => {
                        node.set_description(format!("{}. {}", refused.what, refused.why))
                    }
                    None => node.set_description(self.help.unwrap_or_default()),
                }
            });
            ui.spacing_mut().item_spacing.y = 2.0;
            match self.refused {
                Some(refused) => self.explain(ui, refused, is_wrong, typed, &response),
                None => {
                    if let Some(help) = self.help {
                        about(ui, help, None);
                    }
                }
            }
            response
        })
        .inner
    }

    fn explain(
        &self,
        ui: &mut Ui,
        refused: &Refused,
        is_wrong: bool,
        typed: &mut String,
        field: &Response,
    ) {
        if is_wrong {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.vertical(|ui| {
                    ui.set_width(theme::ICON_SMALL);
                    ui.add_space(1.0);
                    icon(ui, icons::WARNING_CIRCLE, theme::ICON_SMALL, Tone::Bad);
                });
                let said = about(ui, &refused.what, Some(Tone::Bad));
                // It is said when it changes, and does not take the focus.
                ui.ctx().accesskit_node_builder(said.id, |node| {
                    node.set_live(accesskit::Live::Polite);
                });
            });
        } else {
            about(ui, &refused.what, None);
        }
        if !refused.why.is_empty() {
            about(ui, &refused.why, None);
        }
        if let Some(instead) = &refused.instead {
            ui.add_space(4.0);
            let words = format!("Use {instead}");
            if ui
                .add(Button::new(&words).icon(icons::CHECK).small())
                .clicked()
            {
                typed.clone_from(instead);
                field.request_focus();
            }
        }
    }
}

/// Puts the focus into the field of `Checked` with this ID, which is drawn next.
pub fn focus_checked(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug) {
    let id = Id::unique(("field", Id::unique(("checked", id))));
    ui.memory_mut(|memory| memory.request_focus(id));
}

/// Small text that may take several lines, in the soft colour if it has no tone.
fn about(ui: &mut Ui, words: &str, tone: Option<Tone>) -> Response {
    let color = Palette::of(ui).tone(tone.unwrap_or(Tone::Plain));
    let words = RichText::new(words).font(theme::regular(theme::SMALL));
    ui.add(eframe::egui::Label::new(words.color(color)).wrap())
}

/// What was done with a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edited {
    Saved(String),
    /// The button beside who wrote it, such as "Put back".
    Back,
}

/// A name, its value and a button to change it there. What is typed is kept
/// while other parts of the window are open.
pub struct ValueRow<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub value: &'a str,
    /// Said if the value is empty, instead of "Not set".
    pub none: Option<&'a str>,
    /// Who wrote it, and when.
    pub about: Option<&'a str>,
    pub back: Option<&'a str>,
    pub help: Option<&'a str>,
    /// Several lines, which Ctrl+Enter saves.
    pub is_long: bool,
    /// Why it cannot be changed now.
    pub blocked: Option<&'a str>,
}

/// Opens the field of the row `id` by something else than its own button.
pub fn edit(ui: &Ui, id: &str, value: &str) {
    let id = Id::unique(("value", id));
    ui.data_mut(|data| data.insert_temp(id, value.to_owned()));
    go(ui, id, Goes::ToField);
}

pub fn is_edited(ui: &Ui, id: &str) -> bool {
    let id = Id::unique(("value", id));
    ui.data(|data| data.get_temp::<String>(id)).is_some()
}

/// Room for the name before its value.
const NAME: f32 = 128.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Goes {
    ToField,
    ToButton,
}

impl<'a> ValueRow<'a> {
    pub fn new(id: &'a str, name: &'a str, value: &'a str) -> Self {
        Self {
            id,
            name,
            value,
            none: None,
            about: None,
            back: None,
            help: None,
            is_long: false,
            blocked: None,
        }
    }

    /// `check` gives what is wrong with a text.
    pub fn show(self, ui: &mut Ui, check: impl Fn(&str) -> Option<Refused>) -> Option<Edited> {
        let id = Id::unique(("value", self.id));
        let typed: Option<String> = ui.data(|data| data.get_temp(id));
        match typed {
            Some(typed) => self.edit(ui, id, typed, check),
            None => self.read(ui, id),
        }
    }

    fn read(&self, ui: &mut Ui, id: Id) -> Option<Edited> {
        let mut done = None;
        let is_small = theme::is_small(ui);
        if is_small {
            about(ui, self.name, None);
            ui.add_space(-8.0);
        }
        let edit = format!("Edit {}", self.name);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let button = Button::new("Edit").icon(icons::PENCIL_SIMPLE).small();
            let button = ui.add(button.named(&edit).blocked(self.blocked));
            if goes(ui, id) == Some(Goes::ToButton) {
                button.request_focus();
            }
            if button.clicked() {
                ui.data_mut(|data| data.insert_temp(id, self.value.to_owned()));
                go(ui, id, Goes::ToField);
            }
            ui.add_space(4.0);
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                if !is_small {
                    ui.allocate_ui_with_layout(
                        vec2(NAME, 28.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(NAME);
                            ui.add_space(4.0);
                            text(
                                ui,
                                self.name,
                                theme::regular(theme::BODY),
                                Some(Tone::Plain),
                            );
                        },
                    );
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(4.0);
                    done = self.value(ui);
                });
            });
        });
        done
    }

    fn value(&self, ui: &mut Ui) -> Option<Edited> {
        if self.value.is_empty() {
            details(ui, self.none.unwrap_or("Not set"));
        } else {
            super::sentence(ui, self.value);
        }
        let mut done = None;
        if self.about.is_some() || self.back.is_some() {
            let height = match self.back {
                Some(_) => theme::pressable(ui, 28.0),
                None => 18.0,
            };
            // On a phone the button has a line of its own.
            let is_apart = theme::is_small(ui) && self.back.is_some();
            if let Some(about) = self.about.filter(|_| is_apart) {
                faint(ui, about);
            }
            line(ui, height, |ui| {
                if let Some(about) = self.about.filter(|_| !is_apart) {
                    faint(ui, about);
                }
                if let Some(back) = self.back {
                    let name = format!("{back}: {}", self.name);
                    let button = Button::new(back).small().named(&name);
                    if ui.add(button.blocked(self.blocked)).clicked() {
                        done = Some(Edited::Back);
                    }
                }
            });
        }
        done
    }

    fn edit(
        &self,
        ui: &mut Ui,
        id: Id,
        mut typed: String,
        check: impl Fn(&str) -> Option<Refused>,
    ) -> Option<Edited> {
        let refused = check(typed.trim());
        let (field, mut is_saved) = match self.is_long {
            true => self.long(ui, id, &mut typed, refused.as_ref()),
            false => {
                let field = Checked::new(self.id, self.name).help(self.help);
                let field = field.refused(refused.as_ref()).show(ui, &mut typed);
                let entered = ui.input(|input| input.key_pressed(Key::Enter));
                let is_entered = field.lost_focus() && entered;
                (field, is_entered)
            }
        };
        let is_left = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Escape));
        let mut is_closed = is_left;
        if goes(ui, id) == Some(Goes::ToField) {
            field.request_focus();
        }
        let reason = refused.as_ref().map(|refused| refused.what.as_str());
        let blocked = self.blocked.or(reason);
        ui.add_space(4.0);
        super::controls(ui, |ui| {
            right(ui, |ui| {
                let tip = match self.is_long {
                    true => "Save (Ctrl+Enter)",
                    false => "Save (Enter)",
                };
                let save = Button::new("Save").primary().tip(tip).blocked(blocked);
                is_saved |= ui.add(save).clicked();
                is_closed |= ui.add(Button::new("Cancel")).clicked();
            });
        });
        if is_saved && blocked.is_some() {
            // Enter takes the focus away, also when the text is refused.
            field.request_focus();
            is_saved = false;
        }
        if !is_saved && !is_closed {
            ui.data_mut(|data| data.insert_temp(id, typed));
            return None;
        }
        ui.data_mut(|data| data.remove::<String>(id));
        go(ui, id, Goes::ToButton);
        let new = typed.trim();
        (is_saved && !is_closed && new != self.value).then(|| Edited::Saved(new.into()))
    }

    fn long(
        &self,
        ui: &mut Ui,
        id: Id,
        typed: &mut String,
        refused: Option<&Refused>,
    ) -> (Response, bool) {
        let id = id.with("text");
        text(ui, self.name, theme::medium(theme::SMALL), None);
        let focused = ui.memory(|memory| memory.has_focus(id));
        // Before the field makes a new line of it.
        let is_saved =
            focused && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter));
        let field = super::lines_field(ui, id, self.name, typed, 4);
        if let Some(refused) = refused {
            about(ui, &refused.what, Some(Tone::Bad));
        } else if let Some(help) = self.help {
            about(ui, help, None);
        }
        (field, is_saved)
    }
}

/// Where the focus goes in the next frame, when what gets it is there.
fn go(ui: &Ui, id: Id, to: Goes) {
    ui.data_mut(|data| data.insert_temp(id.with("goes"), to));
    ui.ctx().request_repaint();
}

fn goes(ui: &Ui, id: Id) -> Option<Goes> {
    let id = id.with("goes");
    let to = ui.data(|data| data.get_temp(id));
    ui.data_mut(|data| data.remove::<Goes>(id));
    to
}
