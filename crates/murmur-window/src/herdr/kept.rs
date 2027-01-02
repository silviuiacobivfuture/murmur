//! Keeps the arrangement beside the window's settings. What is damaged there is
//! left out, and the rest still counts.

use std::path::{Path, PathBuf};

use murmur_core::{Address, Recipient};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    spaces::{LEAST_WIDTH, MOST_WIDTH, Marks, Sort, Space, Spaces, Tab, from_hex, hex},
    tree::{Cut, Id, MOST_PANES, Node, Pane, Shown, Split, in_bounds},
    views::Place,
};
use crate::{text::one_line, view::View};

const MOST_TABS: usize = 40;
const LONGEST: usize = 60;

fn beside(preferences: &Path) -> PathBuf {
    preferences.with_file_name("herdr.json")
}

pub fn load(preferences: Option<&Path>) -> Spaces {
    let read = preferences.and_then(|path| std::fs::read(beside(path)).ok());
    let value = read.and_then(|bytes| serde_json::from_slice(&bytes).ok());
    value.map_or_else(Spaces::default, |value| spaces(&value))
}

/// Replaces the file in one step, so a crash cannot leave half of it.
pub fn save(preferences: &Path, spaces: &Spaces) -> std::io::Result<()> {
    let path = beside(preferences);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("new");
    std::fs::write(&new, serde_json::to_vec(&value_of(spaces))?)?;
    std::fs::rename(new, path)
}

/// A name that fits everywhere.
pub fn short_name(text: &str) -> String {
    one_line(text, LONGEST).trim().to_owned()
}

fn value_of(spaces: &Spaces) -> Value {
    let all = spaces.all.iter().map(|(id, space)| {
        let tabs = space.tabs.iter().map(|tab| {
            json!({ "name": tab.name, "focus": tab.focus, "zoom": tab.zoom, "root": node_value(&tab.root) })
        });
        let tabs: Vec<_> = tabs.collect();
        (id.clone(), json!({ "label": space.label, "tab": space.tab, "tabs": tabs }))
    });
    let marks = match spaces.marks {
        Marks::Dots => "dots",
        Marks::Symbols => "symbols",
    };
    json!({
        "width": spaces.width,
        "has_sidebar": spaces.has_sidebar,
        "has_views": spaces.has_views,
        "share": spaces.share,
        "marks": marks,
        "sort": spaces.sort.word(),
        "spaces": all.collect::<serde_json::Map<_, _>>(),
    })
}

fn node_value(node: &Node) -> Value {
    match node {
        Node::Pane(pane) => json!({
            "id": pane.id,
            "name": pane.name,
            "machine": pane.shows.as_ref().map(|shown| hex(&shown.machine)),
            "agent": pane.shows.as_ref().map(|shown| shown.agent.as_str()),
            "view": pane.place.as_ref().map(|place| place.view),
            "talk": pane.place.as_ref().and_then(|place| place.talk.as_ref()),
            "work": pane.place.as_ref().and_then(|place| place.work.as_ref()),
        }),
        Node::Split(split) => json!({
            "split": if split.cut == Cut::Down { "down" } else { "right" },
            "ratio": split.ratio,
            "kids": split.kids.iter().map(node_value).collect::<Vec<_>>(),
        }),
    }
}

fn name(value: &Value) -> String {
    value.as_str().map(short_name).unwrap_or_default()
}

/// The view that a pane had.
fn place(kept: &Value) -> Option<Place> {
    let view = View::deserialize(&kept["view"]).ok()?;
    let talk = Recipient::deserialize(&kept["talk"]).ok();
    let work = Address::deserialize(&kept["work"]).ok();
    Some(Place::checked(view, talk, work))
}

fn number(value: &Value) -> f32 {
    value.as_f64().map_or(f32::NAN, |number| number as f32)
}

fn spaces(kept: &Value) -> Spaces {
    let mut spaces = Spaces::default();
    let width = number(&kept["width"]);
    if (LEAST_WIDTH..=MOST_WIDTH).contains(&width) {
        spaces.width = width;
    }
    spaces.has_sidebar = kept["has_sidebar"].as_bool().unwrap_or(true);
    spaces.has_views = kept["has_views"].as_bool().unwrap_or(true);
    spaces.share = in_bounds(number(&kept["share"]));
    if kept["marks"] == "symbols" {
        spaces.marks = Marks::Symbols;
    }
    if kept["sort"] == "priority" {
        spaces.sort = Sort::Priority;
    }
    for (room, space) in kept["spaces"].as_object().into_iter().flatten() {
        let mut tabs = Vec::new();
        for tab in space["tabs"].as_array().into_iter().flatten() {
            if tabs.len() < MOST_TABS {
                tabs.extend(read_tab(&mut spaces, tab));
            }
        }
        let open = space["tab"].as_u64().unwrap_or(0) as usize;
        let space = Space {
            label: name(&space["label"]),
            tab: open.min(tabs.len().saturating_sub(1)),
            tabs,
            is_fresh: false,
        };
        spaces.all.insert(room.clone(), space);
    }
    spaces
}

fn read_tab(spaces: &mut Spaces, kept: &Value) -> Option<Tab> {
    let mut reader = Reader {
        spaces,
        left: MOST_PANES,
        wanted: kept["focus"].as_u64(),
        focus: None,
    };
    let root = reader.node(&kept["root"], 0)?;
    let first = root.panes().first()?.id;
    Some(Tab {
        name: name(&kept["name"]),
        focus: reader.focus.unwrap_or(first),
        zoom: kept["zoom"] == true && root.panes().len() > 1,
        root,
    })
}

/// Gives everything a new ID, since the kept ones could be there twice.
struct Reader<'a> {
    spaces: &'a mut Spaces,
    /// Panes that still fit.
    left: usize,
    wanted: Option<u64>,
    focus: Option<Id>,
}

impl Reader<'_> {
    fn node(&mut self, kept: &Value, depth: usize) -> Option<Node> {
        if !kept.is_object() || depth > MOST_PANES || self.left == 0 {
            return None;
        }
        if let Some(kids) = kept["kids"].as_array() {
            let mut kids = kids.iter().take(2);
            let first = kids.next().and_then(|kid| self.node(kid, depth + 1));
            let second = kids.next().and_then(|kid| self.node(kid, depth + 1));
            return match (first, second) {
                (Some(first), Some(second)) => Some(Node::Split(Split {
                    id: self.spaces.next_id(),
                    cut: match kept["split"] == "down" {
                        true => Cut::Down,
                        false => Cut::Right,
                    },
                    ratio: in_bounds(number(&kept["ratio"])),
                    kids: Box::new([first, second]),
                })),
                (first, second) => first.or(second),
            };
        }
        self.left -= 1;
        let machine = kept["machine"].as_str().and_then(from_hex);
        let agent = kept["agent"].as_str().and_then(|agent| agent.parse().ok());
        let shows = machine.zip(agent);
        let place = place(kept).filter(|_| shows.is_none());
        let pane = Pane {
            place,
            name: name(&kept["name"]),
            ..self
                .spaces
                .pane(shows.map(|(machine, agent)| Shown { machine, agent }))
        };
        if self.wanted.is_some() && kept["id"].as_u64() == self.wanted {
            self.focus = Some(pane.id);
        }
        Some(Node::Pane(pane))
    }
}

#[cfg(test)]
mod tests {
    use murmur_core::MachineId;

    use super::*;

    fn shown(agent: &str) -> Shown {
        Shown {
            machine: MachineId([7; 32]),
            agent: agent.parse().unwrap(),
        }
    }

    #[test]
    fn an_arrangement_survives() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("deep/window.json");
        let mut spaces = Spaces::default();
        spaces.width = 30.0;
        spaces.marks = Marks::Symbols;
        spaces.sort = Sort::Priority;
        let first = spaces.open("one").tabs[0].focus;
        let fresh = spaces.split("one", first, Cut::Down);
        let space = spaces.open("one");
        space.label = "mine".into();
        let tab = &mut space.tabs[0];
        tab.root
            .change(fresh, |pane| pane.shows = Some(shown("api")));
        tab.root.change(first, |pane| pane.name = "left".into());
        let list = spaces.split("one", first, Cut::Right);
        let sheet = spaces.split("one", first, Cut::Right);
        let tab = &mut spaces.open("one").tabs[0];
        let chat = Place::checked(View::Messages, Some("docs@desk".parse().unwrap()), None);
        tab.root.change(list, |pane| pane.place = Some(chat));
        let task = Some(Place::of(View::Task));
        tab.root.change(sheet, |pane| pane.place = task);
        tab.focus = first;
        tab.zoom = true;
        save(&path, &spaces).unwrap();
        let again = load(Some(&path));
        assert_eq!((again.width, again.marks), (30.0, Marks::Symbols));
        assert_eq!(again.sort, Sort::Priority);
        let space = &again.all["one"];
        assert_eq!(space.label, "mine");
        let tab = &space.tabs[0];
        assert!(tab.zoom && !space.is_fresh);
        assert_eq!(tab.root.pane(tab.focus).unwrap().name, "left");
        assert!(space.place_of(&shown("api")).is_some());
        let panes = tab.root.panes();
        let places: Vec<_> = panes.iter().filter_map(|pane| pane.place.clone()).collect();
        assert_eq!(places[0], Place::of(View::Tasks), "of a task its list");
        assert_eq!(places[1].view, View::Messages);
        assert_eq!(places[1].talk, Some("docs@desk".parse().unwrap()));
        assert_eq!(space.place_of(&shown("web")), None);
    }

    #[test]
    fn what_is_damaged_is_left_out() {
        let mut root = json!({ "id": 1, "machine": "no key", "agent": "api" });
        for _ in 0..30 {
            root = json!({ "split": "x", "ratio": 7, "kids": [{ "id": 1, "name": 5 }, root] });
        }
        let kept = json!({
            "width": 900, "share": "x", "marks": 1, "sort": [],
            "spaces": {
                "a": { "tab": 99, "tabs": [{ "root": root, "focus": -3 }, null, { "root": 4 }] },
                "b": 3,
            },
        });
        let spaces = spaces(&kept);
        assert_eq!(spaces.width, Spaces::default().width);
        assert_eq!(spaces.share, 0.5);
        let space = &spaces.all["a"];
        assert_eq!((space.tab, space.tabs.len()), (0, 1));
        let panes = space.tabs[0].root.panes();
        assert!(panes.len() <= MOST_PANES);
        assert!(panes.iter().all(|pane| pane.shows.is_none()));
        assert!(spaces.all["b"].tabs.is_empty());
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("window.json");
        std::fs::write(beside(&path), "{").unwrap();
        assert_eq!(load(Some(&path)), Spaces::default());
        assert_eq!(load(None), Spaces::default());
    }
}
