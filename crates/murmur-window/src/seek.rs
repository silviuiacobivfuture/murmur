//! Search over everything in a room, and the history of what was decided there. The
//! daemon looks, and here is what it found. It belongs to one room.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use eframe::egui::Context;
use murmur_core::{Address, Timestamp};
use murmur_proto::{
    Failure, FindAsk, Findings, Item, MIN_FIND, Past, PastKind, PastLine, Reply, Request, TaskInfo,
};

use crate::app::{App, View};

/// After the last letter, before the daemon looks.
const PATIENCE: Duration = Duration::from_millis(250);
const FOUND: u16 = 30;
const LINES: u16 = 40;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Part {
    #[default]
    Find,
    Past,
}

enum Asked {
    /// The words, and whether it goes on further back.
    Words(String, bool),
    /// The words, in a room that is not shown.
    Room(String, String),
    Past(Whose, bool),
}

/// Which part of the history: its kind and who did it. `None` for all.
type Whose = (Option<PastKind>, Option<Address>);

/// What a room has that is not shown.
pub enum Elsewhere {
    Asked,
    Found(Findings),
    Failed(Failure),
}

#[derive(Default)]
pub struct Seek {
    room: Option<String>,
    pub part: Part,
    pub text: String,
    /// The field takes the focus in the next frame.
    pub focus: bool,
    typed: Option<Instant>,
    /// What was looked for last.
    pub looked: String,
    pub items: Vec<Arc<Item>>,
    pub tasks: Vec<TaskInfo>,
    /// Where to look further back.
    pub next: Option<Timestamp>,
    pub failure: Option<Failure>,
    /// Whether the other rooms are looked at too.
    pub in_all: bool,
    /// By room, with the words that were looked for.
    rooms: HashMap<String, (String, Elsewhere)>,
    /// `None` for all.
    pub kind: Option<PastKind>,
    /// Only what this agent did.
    pub agent: Option<Address>,
    pub lines: Option<Vec<PastLine>>,
    pub more: Option<Timestamp>,
    pub problem: Option<Failure>,
    asked: HashMap<u64, Asked>,
}

impl Seek {
    pub fn words(&self) -> &str {
        self.text.trim()
    }

    pub fn is_short(&self) -> bool {
        self.words().chars().count() < MIN_FIND
    }

    pub fn is_looking(&self) -> bool {
        let is_it = |one: &Asked| matches!(one, Asked::Words(words, _) if *words == self.looked);
        self.asked.values().any(is_it)
    }

    pub fn is_loading(&self) -> bool {
        let is_it = |one: &Asked| matches!(one, Asked::Past(whose, _) if *whose == self.whose());
        self.asked.values().any(is_it)
    }

    pub fn elsewhere(&self, room: &str) -> Option<&Elsewhere> {
        self.rooms.get(room).map(|(_, found)| found)
    }

    pub fn typed(&mut self) {
        self.typed = Some(Instant::now());
    }

    fn whose(&self) -> Whose {
        (self.kind, self.agent.clone())
    }

    pub fn choose(&mut self, kind: Option<PastKind>, agent: Option<Address>) {
        (self.kind, self.agent, self.lines) = (kind, agent, None);
        (self.more, self.problem) = (None, None);
    }
}

impl App {
    /// Opens the search, with words if there are some, or the history.
    pub(crate) fn open_seek(&mut self, text: Option<String>, part: Part) {
        self.tend_seek();
        self.overlay = None;
        self.seek.part = part;
        if let Some(text) = text {
            self.seek.text = text;
        }
        self.seek.focus = part == Part::Find;
        self.go(View::Search);
    }

    /// Who did what to tasks, by day.
    pub(crate) fn open_who_did_what(&mut self) {
        self.open_seek(None, Part::Past);
        self.seek.choose(Some(PastKind::Task), None);
    }

    pub(crate) fn tend_seek(&mut self) {
        if self.seek.room != self.room {
            self.seek = Seek {
                room: self.room.clone(),
                part: self.seek.part,
                text: std::mem::take(&mut self.seek.text),
                focus: self.seek.focus,
                in_all: self.seek.in_all,
                ..Seek::default()
            };
        }
    }

    /// Asks once nothing more was typed for a moment.
    pub(crate) fn look_when_typed(&mut self, ctx: &Context) {
        let seek = &self.seek;
        if seek.is_short() || seek.words() == seek.looked || !self.model.is_online() {
            return;
        }
        let rested = seek.typed.map(|at| at.elapsed());
        match rested.filter(|rested| *rested < PATIENCE) {
            Some(rested) => ctx.request_repaint_after(PATIENCE - rested),
            None => self.look_for(None),
        }
    }

    /// `before` is where it goes on further back.
    pub(crate) fn look_for(&mut self, before: Option<Timestamp>) {
        let text = self.seek.words().to_owned();
        let ask = FindAsk::Words {
            text: text.clone(),
            before,
            limit: FOUND,
        };
        let Some(id) = self.link.ask(Request::Find(ask)) else {
            return;
        };
        let seek = &mut self.seek;
        seek.failure = None;
        if before.is_none() {
            (seek.items, seek.tasks, seek.next) = (Vec::new(), Vec::new(), None);
        }
        seek.looked.clone_from(&text);
        seek.asked.insert(id, Asked::Words(text, before.is_some()));
    }

    /// Looks in the other rooms for what was looked for here, once for each.
    pub(crate) fn look_elsewhere(&mut self) {
        if self.seek.looked != self.seek.words() || !self.model.is_online() {
            return;
        }
        let text = self.seek.looked.clone();
        let here = self.here();
        let all = self.rooms().iter().map(|room| room.id.clone());
        let all: Vec<_> = all.filter(|id| *id != here).collect();
        for room in all {
            let known = self.seek.rooms.get(&room);
            if known.is_some_and(|(words, _)| *words == text) {
                continue;
            }
            let ask = FindAsk::Words {
                text: text.clone(),
                before: None,
                limit: FOUND,
            };
            let Some(id) = self.link.ask_in(Some(room.clone()), Request::Find(ask)) else {
                return;
            };
            let waits = (text.clone(), Elsewhere::Asked);
            self.seek.rooms.insert(room.clone(), waits);
            self.seek.asked.insert(id, Asked::Room(text.clone(), room));
        }
    }

    pub(crate) fn load_past(&mut self, before: Option<Timestamp>) {
        if self.seek.is_loading() || !self.model.is_online() {
            return;
        }
        let whose = self.seek.whose();
        let ask = FindAsk::Past {
            kind: whose.0,
            agent: whose.1.clone(),
            before,
            limit: LINES,
        };
        if let Some(id) = self.link.ask(Request::Find(ask)) {
            self.seek.problem = None;
            let asked = Asked::Past(whose, before.is_some());
            self.seek.asked.insert(id, asked);
        }
    }

    /// Returns the answer if it belongs to somebody else.
    pub(crate) fn seek_answered(
        &mut self,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        let seek = &mut self.seek;
        match (seek.asked.remove(&id), result) {
            (None, result) => return Some(result),
            (Some(Asked::Room(words, room)), result) => {
                let found = match result {
                    Ok(Reply::Found(found)) => Elsewhere::Found(found),
                    Err(failure) => Elsewhere::Failed(failure),
                    Ok(_) => return None,
                };
                let known = seek.rooms.get_mut(&room);
                if let Some(known) = known.filter(|(asked, _)| *asked == words) {
                    known.1 = found;
                }
            }
            // Something else was typed meanwhile.
            (Some(Asked::Words(words, _)), _) if words != seek.looked => {}
            (Some(Asked::Words(_, is_more)), Ok(Reply::Found(found))) => {
                let Findings { items, tasks, next } = found;
                seek.items.extend(items.into_iter().map(Arc::new));
                seek.next = next;
                if !is_more {
                    seek.tasks = tasks;
                }
            }
            (Some(Asked::Words(..)), Err(failure)) => seek.failure = Some(failure),
            (Some(Asked::Past(whose, _)), _) if whose != seek.whose() => {}
            (Some(Asked::Past(_, is_more)), Ok(Reply::Past(past))) => {
                let Past { lines, next } = past;
                let before = seek.lines.take().filter(|_| is_more);
                let mut all = before.unwrap_or_default();
                all.extend(lines);
                (seek.lines, seek.more) = (Some(all), next);
            }
            (Some(Asked::Past(..)), Err(failure)) => seek.problem = Some(failure),
            _ => {}
        }
        None
    }
}
