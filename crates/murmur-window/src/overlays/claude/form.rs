//! The form of one MCP server. What a guide shows can be pasted, and only fills it in. A
//! value that is there already never comes to the window: it stays, until somebody types a
//! new one. The page has the same in `parts/form.js`.

use std::collections::BTreeMap;

use eframe::egui::{Id, Ui};
use murmur_proto::{
    ClaudeChange, ClaudeScope, KEY_MASK, MAX_SERVER_PARTS, McpDraft, McpKind, McpServer, McpShown,
    McpValue,
};

use super::question::ends;
use crate::{
    icons,
    kit::{self, Button, Checked, Field, icon_button, lines_field},
    overlays::parts::{Choice, choice},
    text::one_line,
    theme::{self, Tone},
};

pub(super) const PASTE: &str = "Paste what the guide of the server shows";
pub(super) const PASTE_HELP: &str =
    "A line with claude mcp add, or JSON. It only fills in the form below.";
pub(super) const STAYS: &str = "It stays. Type a new one to change it";

#[derive(Default)]
struct Value {
    name: String,
    value: String,
    /// It is there, and the window does not know it.
    is_kept: bool,
}

pub(super) struct Form {
    /// Its name, if it is there already.
    was: Option<String>,
    paste: String,
    name: String,
    scope: ClaudeScope,
    kind: McpKind,
    command: String,
    args: String,
    url: String,
    env: Vec<Value>,
    headers: Vec<Value>,
}

pub(super) enum Chosen {
    Back,
    Read(String),
    Save(ClaudeChange),
}

fn value_id(kind: &str, index: usize) -> (&str, &'static str, usize) {
    (kind, "server-value", index)
}

pub(super) fn secrets() -> impl Iterator<Item = Id> {
    let values = ["env", "headers"].into_iter().flat_map(|kind| {
        (0..MAX_SERVER_PARTS).map(move |index| Id::unique(("field", value_id(kind, index))))
    });
    values.chain(["server-paste", "server-args"].map(Id::unique))
}

fn values(all: &[Value]) -> BTreeMap<String, McpValue> {
    let named = all.iter().filter(|one| !one.name.trim().is_empty());
    let value = |one: &Value| match one.is_kept && one.value.trim().is_empty() {
        true => McpValue::Kept,
        false => McpValue::typed(&one.value),
    };
    named
        .map(|one| (one.name.trim().to_owned(), value(one)))
        .collect()
}

fn filled(all: &BTreeMap<String, McpValue>) -> Vec<Value> {
    let typed = |value: &McpValue| match value {
        McpValue::Typed(text) => text.0.clone(),
        McpValue::Named(name) => format!("~!{name}"),
        McpValue::Kept => String::new(),
    };
    let all = all.iter().map(|(name, value)| Value {
        name: name.clone(),
        value: typed(value),
        is_kept: false,
    });
    all.collect()
}

impl Form {
    pub(super) fn new(one: Option<&McpServer>) -> Self {
        let none = McpShown::default();
        let shown = one.and_then(|one| one.shown.as_ref()).unwrap_or(&none);
        let kept = |names: &[String]| {
            let names = names.iter().map(|name| Value {
                name: name.clone(),
                value: String::new(),
                is_kept: true,
            });
            names.collect()
        };
        Self {
            was: one.map(|one| one.name.clone()),
            paste: String::new(),
            name: one.map(|one| one.name.clone()).unwrap_or_default(),
            scope: one.map(|one| one.scope).unwrap_or_default(),
            kind: McpKind::from_word(&shown.kind).unwrap_or_default(),
            command: shown.command.clone(),
            args: shown.args.join("\n"),
            url: shown.url.clone(),
            env: kept(&shown.env),
            headers: kept(&shown.headers),
        }
    }

    /// With what the machine read in the pasted text.
    pub(super) fn fill(&mut self, name: String, scope: Option<ClaudeScope>, server: &McpDraft) {
        self.paste.clear();
        if !name.is_empty() {
            self.name = name;
        }
        self.scope = scope.unwrap_or(self.scope);
        self.kind = server.kind;
        self.command.clone_from(&server.command);
        self.args = server.args.join("\n");
        self.url.clone_from(&server.url);
        (self.env, self.headers) = (filled(&server.env), filled(&server.headers));
    }

    pub(super) fn title(&self) -> String {
        match &self.was {
            Some(name) => format!("Change {}", one_line(name, 80)),
            None => "Add a server".into(),
        }
    }

    fn change(&self) -> ClaudeChange {
        let args = self.args.lines().filter(|line| !line.trim().is_empty());
        let server = match self.kind {
            McpKind::Stdio => McpDraft {
                kind: self.kind,
                command: self.command.trim().to_owned(),
                args: args.map(str::to_owned).collect(),
                env: values(&self.env),
                ..McpDraft::default()
            },
            McpKind::Http | McpKind::Sse => McpDraft {
                kind: self.kind,
                url: self.url.trim().to_owned(),
                headers: values(&self.headers),
                ..McpDraft::default()
            },
        };
        ClaudeChange::PutServer {
            name: self.name.trim().to_owned(),
            scope: self.scope,
            server: Box::new(server),
            replaces: self.was.is_some(),
        }
    }

    fn missing(&self) -> Option<&'static str> {
        let is_program = self.kind == McpKind::Stdio;
        match () {
            () if self.name.trim().is_empty() => Some("Give it a name first"),
            () if is_program && self.command.trim().is_empty() => Some("Type its command first"),
            () if !is_program && self.url.trim().is_empty() => Some("Type its address first"),
            () => None,
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, blocked: Option<&str>) -> Option<Chosen> {
        let mut chosen = None;
        if self.was.is_none() {
            area(ui, "server-paste", PASTE, &mut self.paste, Some(PASTE_HELP));
            let is_empty = self.paste.trim().is_empty();
            let why = blocked.or(is_empty.then_some("Paste something first"));
            let button = Button::new("Fill in the form").small().blocked(why);
            if ui.add(button).clicked() {
                chosen = Some(Chosen::Read(self.paste.clone()));
            }
            let name = Checked::new("server-name", "Name").hint("shop-db");
            name.show(ui, &mut self.name);
            kit::text(ui, "For whom it counts", theme::medium(theme::SMALL), None);
            for scope in ClaudeScope::ALL {
                let one = self.scope == scope;
                if pick(
                    ui,
                    ("server-scope", scope.word()),
                    one,
                    [scope.title(), scope.about()],
                ) {
                    self.scope = scope;
                }
            }
        }
        kit::text(ui, "What it is", theme::medium(theme::SMALL), None);
        for kind in McpKind::ALL {
            let is_on = self.kind == kind;
            if pick(ui, ("server-kind", kind.word()), is_on, [kind.title(), ""]) {
                self.kind = kind;
            }
        }
        if self.kind == McpKind::Stdio {
            let command = Checked::new("server-command", "Command").hint("npx");
            command.show(ui, &mut self.command);
            let has_key = self.was.is_some() && self.args.contains(KEY_MASK);
            let help = format!("A key stands as {KEY_MASK}. Leave it, and it stays.");
            let help = has_key.then_some(help.as_str());
            let title = "Arguments, one on each line";
            area(ui, "server-args", title, &mut self.args, help);
            let about = "Such as API_KEY. Nobody sees a value here again.";
            rows(ui, "env", ["Variables", about], &mut self.env);
        } else {
            let url = Checked::new("server-url", "Address").hint("https://shop.example/mcp");
            url.show(ui, &mut self.url);
            let about = "Such as Authorization. Nobody sees a value here again.";
            rows(ui, "headers", ["Headers", about], &mut self.headers);
        }
        match ends(ui, "Go on", false, blocked.or(self.missing())) {
            Some(true) => Some(Chosen::Save(self.change())),
            Some(false) => Some(Chosen::Back),
            None => chosen,
        }
    }
}

fn pick(ui: &mut Ui, id: (&str, &str), is_on: bool, [title, about]: [&str; 2]) -> bool {
    let one = Choice {
        id,
        is_on,
        can: true,
        glyph: icons::CIRCLE_DASHED,
        title,
        about,
    };
    choice(ui, one)
}

fn area(ui: &mut Ui, id: &str, title: &str, typed: &mut String, help: Option<&str>) {
    kit::text(ui, title, theme::medium(theme::SMALL), None);
    lines_field(ui, Id::unique(id), title, typed, 3);
    if let Some(help) = help {
        kit::note(ui, help);
    }
}

fn rows(ui: &mut Ui, kind: &str, [title, about]: [&str; 2], all: &mut Vec<Value>) {
    kit::text(ui, title, theme::medium(theme::SMALL), None);
    let mut gone = None;
    for (index, one) in all.iter_mut().enumerate() {
        let spoken = match one.name.trim() {
            "" => title.to_owned(),
            name => one_line(name, 80),
        };
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                if icon_button(ui, icons::X, &format!("Take out {spoken}")).clicked() {
                    gone = Some(index);
                }
                let down = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
                ui.with_layout(down, |ui| {
                    let half = (ui.available_width() - 8.0) / 2.0;
                    let size = eframe::egui::vec2(half, ui.available_height());
                    ui.allocate_ui(size, |ui| match one.is_kept {
                        true => {
                            kit::text(ui, spoken.as_str(), theme::regular(theme::BODY), None);
                        }
                        false => {
                            let field = Field::new((kind, "server-name", index), "Name");
                            field.show(ui, &mut one.name);
                        }
                    });
                    let hint = if one.is_kept { STAYS } else { "Value" };
                    let said = format!("Value of {spoken}");
                    let field = Field::new(value_id(kind, index), hint).secret();
                    field.named(&said).show(ui, &mut one.value);
                });
            });
        });
    }
    if let Some(index) = gone {
        all.remove(index);
    }
    let can = all.len() < MAX_SERVER_PARTS;
    let said = format!("Add one: {title}");
    let add = Button::new("Add one")
        .icon(icons::PLUS)
        .named(&said)
        .small();
    let why = (!can).then_some("There are too many already");
    if ui.add(add.blocked(why)).clicked() {
        all.push(Value::default());
    }
    kit::text(ui, about, theme::regular(theme::SMALL), Some(Tone::Plain));
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use murmur_proto::Secret;

    use super::*;

    #[test]
    fn what_is_there_stays_until_somebody_types_a_new_value() {
        let one = McpServer {
            name: "db".into(),
            shown: Some(McpShown {
                kind: "stdio".into(),
                command: "npx".into(),
                env: vec!["DB_KEY".into(), "DB_URL".into()],
                ..McpShown::default()
            }),
            ..McpServer::default()
        };
        let mut form = Form::new(Some(&one));
        form.env[1].value = "~!db-url".into();
        let ClaudeChange::PutServer {
            server, replaces, ..
        } = form.change()
        else {
            panic!("no server");
        };
        assert!(replaces);
        assert_eq!(server.env["DB_KEY"], McpValue::Kept);
        assert_eq!(server.env["DB_URL"], McpValue::Named("db-url".into()));
    }

    #[test]
    fn a_pasted_server_fills_in_the_form() {
        let mut form = Form::new(None);
        let env = [("KEY".to_owned(), McpValue::Typed(Secret("abc".into())))];
        let draft = McpDraft {
            command: "npx".into(),
            args: vec!["-y".into(), "shop".into()],
            env: env.into(),
            ..McpDraft::default()
        };
        form.fill("shop".into(), Some(ClaudeScope::All), &draft);
        let expected = ClaudeChange::PutServer {
            name: "shop".into(),
            scope: ClaudeScope::All,
            server: Box::new(draft),
            replaces: false,
        };
        assert_eq!(form.change(), expected);
        assert!(form.missing().is_none());
    }
}
