//! One transcript, as far as it is loaded: that of an agent, or of one of its
//! subagents. All texts in it are untrusted, and only ever shown as text.

use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

use murmur_proto::{Cursor, Failure, WorkEntry, WorkKind, WorkPage, WorkState};

use super::{
    change::{self, Change},
    words,
};
use crate::text;

/// More entries than this are dropped at the start, to bound memory use.
const MAX: usize = 4_000;
const KEPT: usize = MAX / 4 * 3;
/// How many parts of one text are loaded. More would make the window slow.
pub const MAX_PARTS: u8 = 8;

/// The ID of a subagent, or `None` for the agent itself.
pub type Id = Option<String>;

/// An entry, with what was loaded of its text since.
pub struct Piece {
    pub key: String,
    pub entry: WorkEntry,
    /// Only its size and kind are known.
    pub is_picture: bool,
    /// Bytes of the text that are here, if it was loaded any further.
    pub next: u64,
    pub parts: u8,
    pub is_busy: bool,
    /// Why the rest was not loaded.
    pub broken: Option<String>,
    /// What the use of a tool changed in a file.
    pub change: Option<Change>,
}

impl Piece {
    fn new(mut entry: WorkEntry) -> Self {
        let is_picture = entry.text.is_empty()
            && entry.size > 0
            && matches!(entry.kind, WorkKind::Text | WorkKind::Result);
        entry.text = text::clean(&entry.text);
        Self {
            key: key(&entry),
            change: change::of(&entry),
            entry,
            is_picture,
            next: 0,
            parts: 0,
            is_busy: false,
            broken: None,
        }
    }

    /// Takes a part of the text. The first one replaces the start that is here.
    pub fn grow(&mut self, part: &str, next: Option<u64>) {
        if self.next == 0 {
            self.entry.text.clear();
        }
        self.entry.text += &text::clean(part);
        self.next = next.unwrap_or_default();
        self.entry.is_cut = next.is_some();
        self.parts += 1;
        self.change = change::of(&self.entry);
    }
}

pub fn key(entry: &WorkEntry) -> String {
    format!("{} {}", entry.cursor.0, entry.block)
}

/// The use of a tool with its results, or a thought. All by their place in
/// `Track::pieces`.
#[derive(Default)]
pub struct Step {
    pub key: String,
    pub at: Option<u64>,
    pub tool: Option<usize>,
    pub thought: Option<usize>,
    pub results: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    Notice,
    /// Steps that followed each other.
    Steps,
    /// The one step is a subagent.
    Subagent,
    /// The one step is a message to another agent.
    Sent,
}

/// What belongs together.
pub struct Block {
    pub kind: Kind,
    pub key: String,
    pub steps: Vec<Step>,
    /// The first entry of it.
    pub piece: usize,
}

/// Which part of a transcript a page is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Newest,
    Before,
    After,
}

/// Why nothing came, and until when asking again is of no use.
pub struct Stuck {
    pub failure: Failure,
    pub until: Instant,
    /// What it depended on, see `App::work_sign`.
    pub sign: String,
}

#[derive(Default)]
pub struct Track {
    pub id: Id,
    pub pieces: Vec<Piece>,
    pub blocks: Vec<Block>,
    known: HashSet<String>,
    /// The names of groups, by the keys of their steps.
    groups: HashMap<String, String>,
    pub is_loaded: bool,
    pub is_busy: bool,
    pub is_missing: bool,
    pub stuck: Option<Stuck>,
    pub older: Option<Cursor>,
    pub newer: Option<Cursor>,
    pub skipped: u64,
    /// When news were asked for last.
    pub asked: Option<Instant>,
}

/// What a page added.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub entries: usize,
    /// Without the results of tools, which are part of another line.
    pub lines: usize,
}

impl Track {
    pub fn new(id: Id) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }

    pub fn absorb(&mut self, page: WorkPage, part: Part) -> Added {
        self.stuck = None;
        if page.state == WorkState::Changed {
            // It was replaced, so everything is read again.
            *self = Self::new(self.id.take());
            return Added::default();
        }
        self.is_missing = page.state == WorkState::Missing && self.pieces.is_empty();
        self.is_loaded = true;
        if page.state == WorkState::Missing {
            return Added::default();
        }
        self.skipped += u64::from(page.skipped);
        if part != Part::After {
            self.older = page.older;
        }
        if part != Part::Before && page.newer.is_some() {
            self.newer = page.newer;
        }
        let mut fresh = Vec::new();
        for entry in page.entries {
            if self.known.insert(key(&entry)) {
                fresh.push(Piece::new(entry));
            }
        }
        let is_result = |piece: &&Piece| piece.entry.kind == WorkKind::Result;
        let added = Added {
            entries: fresh.len(),
            lines: fresh.len() - fresh.iter().filter(is_result).count(),
        };
        if fresh.is_empty() {
            return added;
        }
        match part {
            Part::Before => drop(self.pieces.splice(..0, fresh)),
            _ => self.pieces.extend(fresh),
        }
        self.arrange();
        added
    }

    pub fn drop_oldest(&mut self) {
        if self.pieces.len() <= MAX {
            return;
        }
        let mut start = self.pieces.len() - KEPT;
        // A cursor is for a whole line.
        let line = |place: usize| &self.pieces[place].entry.cursor;
        while start > 0 && line(start - 1) == line(start) {
            start -= 1;
        }
        self.older = Some(line(start).clone());
        for piece in self.pieces.drain(..start) {
            self.known.remove(&piece.key);
        }
        self.arrange();
        // The names of groups that are gone.
        let steps = self.blocks.iter().flat_map(|block| &block.steps);
        let keys: HashSet<_> = steps.map(|step| step.key.as_str()).collect();
        self.groups.retain(|key, _| keys.contains(key.as_str()));
    }

    pub fn piece(&mut self, key: &str) -> Option<&mut Piece> {
        self.pieces.iter_mut().find(|piece| piece.key == key)
    }

    pub fn step(&self, key: &str) -> Option<&Step> {
        let mut steps = self.blocks.iter().flat_map(|block| &block.steps);
        steps.find(|step| step.key == key)
    }

    /// Learns which subagent a tool started from a later look at the same lines.
    pub fn name_subagents(&mut self, entries: &[WorkEntry]) {
        for entry in entries.iter().filter(|entry| entry.subagent.is_some()) {
            if let Some(known) = self.piece(&key(entry)) {
                known.entry.subagent.clone_from(&entry.subagent);
            }
        }
        self.arrange();
    }

    /// Puts what belongs together into blocks.
    fn arrange(&mut self) {
        let mut blocks: Vec<Block> = Vec::new();
        // Where the step of each use of a tool is.
        let mut steps: HashMap<&str, (usize, usize)> = HashMap::new();
        let mut is_open = false;
        for (place, piece) in self.pieces.iter().enumerate() {
            let entry = &piece.entry;
            let kind = match entry.kind {
                WorkKind::Text => Kind::Text,
                WorkKind::Notice => Kind::Notice,
                _ => Kind::Steps,
            };
            if kind != Kind::Steps {
                is_open = false;
                blocks.push(Block {
                    kind,
                    key: piece.key.clone(),
                    steps: Vec::new(),
                    piece: place,
                });
                continue;
            }
            let call = entry.call.as_deref();
            let known = call.and_then(|call| steps.get(call)).copied();
            if let (WorkKind::Result, Some((block, step))) = (entry.kind, known) {
                blocks[block].steps[step].results.push(place);
                continue;
            }
            let first = call.filter(|_| known.is_none());
            let mut step = Step {
                key: first.map_or_else(|| piece.key.clone(), |call| format!("call {call}")),
                at: entry.at,
                ..Step::default()
            };
            match entry.kind {
                WorkKind::Tool => step.tool = Some(place),
                WorkKind::Thinking => step.thought = Some(place),
                _ => step.results.push(place),
            }
            let kind = match step.tool {
                Some(_) => kind_of(entry),
                None => Kind::Steps,
            };
            if kind != Kind::Steps || !is_open {
                is_open = kind == Kind::Steps;
                blocks.push(Block {
                    kind,
                    key: step.key.clone(),
                    steps: Vec::new(),
                    piece: place,
                });
            }
            let block = blocks.len() - 1;
            if let Some(call) = first {
                steps.insert(call, (block, blocks[block].steps.len()));
            }
            blocks[block].steps.push(step);
        }
        // A group keeps its name when it grows at either end, so it stays open.
        for block in blocks.iter_mut().filter(|block| block.kind == Kind::Steps) {
            let known = block.steps.iter().find_map(|s| self.groups.get(&s.key));
            let name = known.cloned();
            block.key = name.unwrap_or_else(|| format!("group {}", block.key));
            for step in &block.steps {
                self.groups.insert(step.key.clone(), block.key.clone());
            }
        }
        self.blocks = blocks;
    }

    pub fn has_failed(&self, step: &Step) -> bool {
        step.results.iter().any(|at| self.pieces[*at].entry.failed)
    }

    pub fn subagent_of(&self, step: &Step) -> Option<&String> {
        let pieces = step.tool.iter().chain(&step.results);
        pieces
            .filter_map(|at| self.pieces[*at].entry.subagent.as_ref())
            .next()
    }
}

/// What the use of a tool is. Few are more than a step among others.
fn kind_of(entry: &WorkEntry) -> Kind {
    match words::deed_of(&entry.name).group {
        _ if entry.subagent.is_some() => Kind::Subagent,
        "agent" => Kind::Subagent,
        "message" => Kind::Sent,
        _ => Kind::Steps,
    }
}

impl Step {
    pub fn is_unanswered(&self) -> bool {
        self.tool.is_some() && self.results.is_empty()
    }
}

#[cfg(test)]
#[path = "track_tests.rs"]
mod tests;
