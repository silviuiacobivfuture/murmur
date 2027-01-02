//! What stands between the messages by its time: the steps of the agent, and the commands
//! that ran in it. Their heights are known once they were drawn.

use std::collections::{HashMap, HashSet};

use eframe::egui::{Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2};
use murmur_core::Recipient;
use murmur_proto::{CommandRun, EntryId};

use super::steps;
use crate::{
    app::App,
    threads::Entry,
    views::{
        message_lines, runs, work, work_entry,
        work_lines::{Line, What},
        work_list::Sign,
        work_tree,
    },
    work::talks::start,
};

const BETWEEN: f32 = 8.0;
/// Between the steps of an agent.
const CLOSE: f32 = 4.0;
/// Until a command, a line, or a text was drawn.
const USUAL: f32 = 110.0;
const LINE: f32 = 32.0;
const TEXT: f32 = 80.0;
/// What is so far out of sight is not drawn.
const AWAY: f32 = 200.0;

enum One {
    Run(CommandRun),
    Step(Line),
}

impl One {
    fn key(&self) -> &str {
        match self {
            Self::Run(run) => &run.id,
            Self::Step(line) => &line.key,
        }
    }

    fn stamp(&self) -> u64 {
        match self {
            Self::Run(_) => 0,
            Self::Step(line) => line.stamp,
        }
    }

    fn usual(&self) -> f32 {
        match self {
            Self::Run(_) => USUAL,
            Self::Step(line) if matches!(line.what, What::Fold(_)) => LINE,
            Self::Step(_) => TEXT,
        }
    }

    fn gap(&self) -> f32 {
        match self {
            Self::Run(_) => BETWEEN,
            Self::Step(_) => CLOSE,
        }
    }
}

/// What the items were made from.
struct Made {
    sign: Sign,
    runs: Vec<CommandRun>,
    history: (u64, usize, bool),
    fresh: Option<(Option<EntryId>, usize)>,
    unfolded: usize,
}

/// What was pressed on them.
#[derive(Default)]
pub struct Asked {
    /// A command is put into the field again.
    pub again: Option<CommandRun>,
    pub step: Option<work_entry::Wish>,
    /// The view of the work opens, where it says what helps.
    pub see: bool,
}

impl Asked {
    /// Whether something opens or closes in its place.
    pub fn opens(&self) -> bool {
        matches!(self.step, Some(work_entry::Wish::Toggle(_)))
    }

    pub fn carry_out(self, app: &mut App, ui: &Ui, with: &Recipient) {
        if let Some(run) = self.again {
            put_again(app, with, &run);
        }
        match self.step {
            None => {}
            // It can lead to another agent, which is not a matter of this chat.
            Some(wish @ work_entry::Wish::Go(_)) => work::carry_out(app, ui, wish),
            Some(wish) => app.with_chat(|app| work::carry_out(app, ui, wish)),
        }
        if let (true, Recipient::Agent(who)) = (self.see, with) {
            app.open_work(who.clone());
        }
    }
}

#[derive(Default)]
pub struct Items {
    made: Option<Made>,
    all: Vec<(u64, One)>,
    /// How many of them stand before each message. The rest stands at the end.
    before: Vec<usize>,
    /// Each with the stamp of what was measured.
    heights: HashMap<String, (u64, f32)>,
    /// The subagents whose steps are among them, which are read as well.
    pub subagents: Vec<String>,
}

impl Items {
    /// What was before the messages that are loaded comes with those. Returns whether
    /// anything changed. The work of the chat is in `App::work` here.
    pub fn place(
        &mut self,
        app: &App,
        with: &Recipient,
        entries: &[Entry],
        has_older: bool,
    ) -> bool {
        let (sign, runs) = (Sign::of(app), app.runs(with));
        let history = (app.model.history.version, entries.len(), has_older);
        let unfolded = app.talk.unfolded.len();
        let is_same = self.made.as_ref().is_some_and(|made| {
            made.sign.is_same(&sign)
                && (made.history, made.fresh, made.unfolded) == (history, app.talk.fresh, unfolded)
                && made.runs == runs
        });
        if is_same {
            return false;
        }
        (self.all, self.subagents) = steps_of(app, with, entries, runs);
        let commands = runs.iter().map(|run| (run.at, One::Run(run.clone())));
        self.all.extend(commands);
        // Equal times keep the order of the transcript.
        self.all.sort_by_key(|(at, _)| *at);
        let time = |entry: &Entry| entry.item.timestamp.millis;
        if let Some(first) = entries.first().filter(|_| has_older) {
            self.all.retain(|(at, _)| *at >= time(first));
        }
        let mut count = 0;
        self.before = entries
            .iter()
            .map(|entry| {
                let until = self.all.partition_point(|(at, _)| *at <= time(entry));
                count = until.max(count);
                count
            })
            .collect();
        self.made = Some(Made {
            sign,
            runs: runs.to_vec(),
            history,
            fresh: app.talk.fresh,
            unfolded,
        });
        true
    }

    /// How many lines stand before a message, counted from the start of the chat.
    pub fn until(&self, index: usize) -> usize {
        self.before.get(index).copied().unwrap_or(self.all.len())
    }

    /// The steps among those that stand between two messages.
    pub fn steps(&self, from: usize, until: usize) -> usize {
        let range = self.all.get(self.until(from)..self.until(until));
        let is_step = |(_, one): &&(u64, One)| match one {
            One::Step(line) => line.rails.is_empty() && matches!(line.what, What::Fold(_)),
            One::Run(_) => false,
        };
        range.unwrap_or_default().iter().filter(is_step).count()
    }

    fn range(&self, index: usize) -> std::ops::Range<usize> {
        let from = index.checked_sub(1).map_or(0, |index| self.until(index));
        from..self.until(index)
    }

    fn rest(&self) -> std::ops::Range<usize> {
        self.before.last().copied().unwrap_or(0)..self.all.len()
    }

    fn height_in(&self, range: std::ops::Range<usize>) -> f32 {
        let height = |one: &One| {
            let known = self.heights.get(one.key()).map(|(_, height)| *height);
            known.unwrap_or_else(|| one.usual()) + one.gap()
        };
        let items = self.all.get(range).unwrap_or_default();
        items.iter().map(|(_, one)| height(one)).sum()
    }

    pub fn height(&self, index: usize) -> f32 {
        self.height_in(self.range(index))
    }

    pub fn forget_width(&mut self) {
        self.heights.clear();
    }

    /// Draws those before a message. `place` ends where that one begins.
    pub fn draw(&mut self, app: &App, ui: &mut Ui, index: usize, place: Rect, asked: &mut Asked) {
        self.column(app, ui, self.range(index), place, asked);
    }

    /// Draws those after the last message.
    pub fn draw_rest(&mut self, app: &App, ui: &mut Ui, asked: &mut Asked) {
        let range = self.rest();
        if range.is_empty() {
            return;
        }
        let corner = ui.cursor().min;
        let width = ui.available_width();
        let size = Vec2::new(width, self.height_in(range.clone()));
        let place = Rect::from_min_size(corner, size);
        self.column(app, ui, range.clone(), place, asked);
        let size = Vec2::new(width, self.height_in(range));
        ui.advance_cursor_after_rect(Rect::from_min_size(corner, size));
    }

    fn column(
        &mut self,
        app: &App,
        ui: &mut Ui,
        range: std::ops::Range<usize>,
        place: Rect,
        asked: &mut Asked,
    ) {
        let seen = ui.clip_rect().expand(AWAY);
        let mut top = place.top();
        let who = app.work.who.as_ref();
        let items = self.all.get(range).unwrap_or_default();
        for (index, (_, one)) in items.iter().enumerate() {
            let known = self.heights.get(one.key()).copied();
            let tall = known.map_or_else(|| one.usual(), |(_, tall)| tall);
            let size = Vec2::new(place.width(), tall);
            let part = Rect::from_min_size(pos2(place.left(), top), size);
            let is_current = known.is_some_and(|(stamp, _)| stamp == one.stamp());
            if is_current && !seen.intersects(part) {
                top += tall + one.gap();
                continue;
            }
            // Not by its place among the drawn ones, or the keys would lose it.
            let id = ui.scope_id().with(("item", one.key()));
            let builder = UiBuilder::new().scope_id(id);
            let drawn = match one {
                One::Run(run) => ui.scope_builder(builder.max_rect(part), |ui| {
                    if runs::draw(ui, run, true) {
                        asked.again = Some(run.clone());
                    }
                }),
                One::Step(line) => {
                    let next = items.get(index + 1).map(|(_, next)| next);
                    for (depth, is_subagent) in line.rails.iter().enumerate() {
                        let goes_on =
                            matches!(next, Some(One::Step(next)) if next.rails.len() > depth);
                        let more = if goes_on { CLOSE } else { 0.0 };
                        work_entry::rail(ui, part, depth, more, *is_subagent);
                    }
                    let space = work_entry::space(ui, line.rails.len());
                    let inside = part.with_min_x(part.left() + space);
                    ui.scope_builder(builder.max_rect(inside), |ui| {
                        if let Some(who) = who {
                            work_entry::draw(app, ui, who, line, &mut asked.step);
                        }
                    })
                }
            };
            let actual = drawn.response.rect.height();
            if !is_current || (tall - actual).abs() > 0.5 {
                let measured = (one.stamp(), actual);
                self.heights.insert(one.key().to_owned(), measured);
                ui.ctx().request_repaint();
            }
            top += actual + one.gap();
        }
    }
}

fn steps_of(
    app: &App,
    with: &Recipient,
    entries: &[Entry],
    runs: &[CommandRun],
) -> (Vec<(u64, One)>, Vec<String>) {
    let Recipient::Agent(who) = with else {
        return Default::default();
    };
    // Until its own work is read, that of the agent before is still here.
    if app.work.who.as_ref() != Some(who) || steps::closed(app, who).is_some() {
        return Default::default();
    }
    let texts = entries.iter().filter_map(Entry::message);
    let texts = texts.map(|message| start(&message.text));
    let typed = runs.iter().map(|run| start(&runs::typed_of(run)));
    let said: HashSet<_> = texts.chain(typed).collect();
    let (lines, subagents) = work_tree::beside_messages(app, who, &said);
    let lines = lines.into_iter();
    let lines = lines.map(|(at, line)| (at, One::Step(line))).collect();
    (lines, subagents)
}

/// Those whose steps are open are asked for news too.
pub fn watch(app: &mut App, subagents: &[String]) {
    let list = &mut app.talk.work.list;
    if list.subagents() != subagents {
        list.watch(subagents.to_vec());
    }
}

/// A chat without any message. Returns whether the agent did something all the same.
pub(super) fn alone(app: &mut App, ui: &mut Ui, with: &Recipient) -> bool {
    let mut layout = std::mem::take(&mut app.talk.layout);
    let items = &mut layout.items;
    app.swap_chat_work();
    let shown = &*app;
    let has_older = shown.model.history.has_older();
    items.place(shown, with, &[], false);
    let has_some = !items.all.is_empty() && !has_older;
    let mut asked = Asked::default();
    let mut press = None;
    if has_some {
        ScrollArea::vertical()
            .id_salt(("steps", with))
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                items.draw_rest(shown, ui, &mut asked);
                steps::reason(shown, ui, with, &mut asked);
                press = message_lines::now(shown, ui, with);
            });
    }
    app.swap_chat_work();
    watch(app, &layout.items.subagents);
    app.talk.layout = layout;
    asked.carry_out(app, ui, with);
    if let Some(press) = press {
        press.carry_out(app);
    }
    has_some
}

/// Puts a command into the field, unless something is written there.
fn put_again(app: &mut App, with: &Recipient, run: &CommandRun) {
    let draft = app.talk.drafts.entry(with.clone()).or_default();
    if !draft.is_empty() {
        let words = "There is a text in the field already";
        return app.notices.refused(words.into());
    }
    draft.text = runs::typed_of(run);
    app.talk.focus = true;
}
