//! Counts the tokens of each turn, and keeps how full the context of each agent is and what
//! Claude Code estimates that it cost. The number of a turn comes from Claude's API, and Claude
//! Code passes it to murmur's module when the turn ends. Nothing is estimated: a turn
//! without a number counts as not known.

use std::collections::BTreeMap;

use jiff::{Timestamp, tz::TimeZone};
use murmur_core::Label;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    AgentSpent, ContextUse, CostTold, Spending, TaskState, Told, TurnUsed, UsedFacts,
};
use serde::{Deserialize, Serialize};

use super::plans;
use crate::hub::now;

/// In the settings of the room.
const USED: &str = "used";
/// Turns that were counted, so that none counts twice. The newest ones stay.
const MAX_TURNS: usize = 300;
/// Tasks with a number of their own. What the oldest ones used stays with their project.
const MAX_TASKS: usize = 100;
/// Of what the module says in one go.
const MAX_AT_ONCE: usize = 100;
const MAX_NAME: usize = 100;
/// More than any turn can have, so it is no number.
const MAX_TOKENS: u64 = 1_000_000_000_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    /// By Claude session, with the last name of each.
    agents: BTreeMap<String, (Label, Spending)>,
    gone: Spending,
    tasks: BTreeMap<String, Spending>,
    turns: Vec<String>,
    /// By Claude session. What was there before the first number is not murmur's to count.
    costs: BTreeMap<String, u64>,
    context: BTreeMap<String, ContextUse>,
    /// By Claude session: what its conversation used.
    talks: BTreeMap<String, Spending>,
    /// By Claude session: what it used on the last day on which it worked, with that day.
    days: BTreeMap<String, (String, Spending)>,
}

/// The day on this machine, such as 2026-05-31.
fn today() -> String {
    let now = Timestamp::now().to_zoned_datetime(TimeZone::system());
    now.date().to_string()
}

fn load(engine: &Engine) -> Book {
    let stored = engine.setting(USED).ok().flatten();
    let read = |json: Vec<u8>| serde_json::from_slice(&json).ok();
    stored.and_then(read).unwrap_or_default()
}

/// What the module of a Claude can say of a turn. It runs beside other programs.
fn checked(mut turn: TurnUsed) -> Option<TurnUsed> {
    let is_plain =
        |text: &str| !text.is_empty() && text.len() <= MAX_NAME && !text.contains(char::is_control);
    if !is_plain(&turn.id) {
        return None;
    }
    if !is_plain(&turn.model) {
        turn.model = "unknown model".into();
    }
    let is_number = |count: u64| count <= MAX_TOKENS;
    turn.tokens = turn.tokens.filter(|tokens| {
        [
            tokens.input,
            tokens.output,
            tokens.cache_read,
            tokens.cache_write,
        ]
        .into_iter()
        .all(is_number)
    });
    Some(turn)
}

fn checked_context(mut context: ContextUse) -> Option<ContextUse> {
    context.tokens.output = 0;
    if context.model.len() > MAX_NAME || context.model.contains(char::is_control) {
        context.model.clear();
    }
    context.window = context
        .window
        .filter(|window| (1..=MAX_TOKENS).contains(window));
    (context.tokens.all() <= MAX_TOKENS).then_some(context)
}

impl Book {
    /// What counts only for its conversation, and only for this day.
    fn lately(&mut self, session: &str) -> [&mut Spending; 2] {
        let today = today();
        let day = self.days.entry(session.to_owned()).or_default();
        if day.0 != today {
            *day = (today, Spending::default());
        }
        let talk = self.talks.entry(session.to_owned()).or_default();
        [talk, &mut day.1]
    }

    /// The same agent in a new conversation, which used nothing yet.
    fn carry(&mut self, from: &str, to: &str) {
        fn moved<T>(all: &mut BTreeMap<String, T>, from: &str, to: &str) {
            if let Some(one) = all.remove(from) {
                all.insert(to.to_owned(), one);
            }
        }
        moved(&mut self.agents, from, to);
        moved(&mut self.days, from, to);
        // Claude Code can go on with the sum of before, and that is not new.
        moved(&mut self.costs, from, to);
        self.talks.remove(from);
        self.context.remove(from);
    }

    /// Returns whether it is a new turn.
    fn count(
        &mut self,
        (session, name): (&str, &Label),
        task: Option<&str>,
        turn: &TurnUsed,
        now: u64,
    ) -> bool {
        let id = format!("{session} {}", turn.id);
        if self.turns.contains(&id) {
            return false;
        }
        self.turns.push(id);
        let surplus = self.turns.len().saturating_sub(MAX_TURNS);
        self.turns.drain(..surplus);
        let agent = self.agents.entry(session.to_owned());
        let agent = agent.or_insert_with(|| (name.clone(), Spending::default()));
        agent.0 = name.clone();
        agent.1.count(turn, now);
        for more in self.lately(session) {
            more.count(turn, now);
        }
        if let Some(task) = task {
            let task = self.tasks.entry(task.to_owned()).or_default();
            task.count(turn, now);
        }
        true
    }

    /// Claude Code says what the whole conversation cost. What came since the last time
    /// belongs to what the agent works on now. Returns whether there is something new.
    fn pay(&mut self, (session, name): (&str, &Label), task: Option<&str>, told: CostTold) -> bool {
        let held = self.costs.insert(session.to_owned(), told.micros);
        let more = match held {
            None => 0,
            // It began again, as after `/clear`.
            Some(held) => told.micros.checked_sub(held).unwrap_or(told.micros),
        };
        let agent = self.agents.entry(session.to_owned());
        let agent = agent.or_insert_with(|| (name.clone(), Spending::default()));
        if more == 0 && agent.1.cost.is_some() {
            return held != Some(told.micros);
        }
        let more = CostTold {
            micros: more,
            ..told
        };
        agent.1.pay(more);
        for lately in self.lately(session) {
            lately.pay(more);
        }
        if let Some(task) = task.filter(|_| more.micros > 0) {
            self.tasks.entry(task.to_owned()).or_default().pay(more);
        }
        true
    }

    /// Puts agents that left together, and old tasks into their project.
    fn tidy(&mut self, is_here: impl Fn(&str) -> bool) {
        let all = std::mem::take(&mut self.agents);
        for (session, (name, spending)) in all {
            match is_here(&session) {
                true => _ = self.agents.insert(session, (name, spending)),
                false => self.gone.add(&spending),
            }
        }
        self.costs.retain(|session, _| is_here(session));
        self.context.retain(|session, _| is_here(session));
        self.talks.retain(|session, _| is_here(session));
        self.days.retain(|session, _| is_here(session));
        while self.tasks.keys().filter(|key| key.contains('-')).count() > MAX_TASKS {
            let of_tasks = self.tasks.iter().filter(|(key, _)| key.contains('-'));
            let oldest = of_tasks.min_by_key(|(_, spending)| spending.since);
            let Some(key) = oldest.map(|(key, _)| key.clone()) else {
                return;
            };
            let spending = self.tasks.remove(&key).unwrap_or_default();
            let project = key.rsplit_once('-').map_or("", |(project, _)| project);
            let project = self.tasks.entry(project.to_owned()).or_default();
            project.add(&spending);
        }
    }
}

/// The task that an agent works on or reviews. The one that began last, if there are more.
fn task_of(engine: &Engine, name: &Label) -> Option<String> {
    let machine = engine.last_name(engine.id())?;
    let is_me = |one: &Option<murmur_core::Address>| {
        one.as_ref()
            .is_some_and(|one| one.agent == *name && one.machine == machine)
    };
    let tasks = engine.tasks().into_iter().map(|task| task.info);
    let mut mine: Vec<_> = tasks
        .filter(|info| match info.state {
            TaskState::InWork => is_me(&info.worker),
            TaskState::Review => is_me(&info.reviewer),
            _ => false,
        })
        .collect();
    mine.sort_by_key(|info| (info.state == TaskState::InWork, info.since));
    let task = mine.pop()?;
    Some(task.key)
}

/// Notes what a Claude said of its turns, its context and its cost. Returns whether
/// something was new.
pub(crate) fn count(engine: &Engine, session: &str, told: &Told) -> Result<bool, EngineError> {
    let has_plan = plans::note(engine, session, told)?;
    if told.turns.is_empty() && told.context.is_none() && told.cost.is_none() {
        return Ok(has_plan);
    }
    let Some(name) = engine.agents_where(|one| one == session).pop() else {
        return Ok(false);
    };
    let mut book = load(engine);
    let task = task_of(engine, &name);
    let mut is_new = false;
    let turns = told.turns.iter().take(MAX_AT_ONCE).cloned();
    for turn in turns.filter_map(checked) {
        is_new |= book.count((session, &name), task.as_deref(), &turn, now());
    }
    if let Some(context) = told.context.clone().and_then(checked_context) {
        let held = book.context.get(session).cloned().unwrap_or_default();
        let is_same = ContextUse {
            at: held.at,
            ..context.clone()
        } == held;
        if !is_same {
            let at = now();
            let context = ContextUse { at, ..context };
            book.context.insert(session.to_owned(), context);
            is_new = true;
        }
    }
    if let Some(cost) = told.cost.filter(|cost| cost.micros <= MAX_TOKENS) {
        is_new |= book.pay((session, &name), task.as_deref(), cost);
    }
    if !is_new {
        return Ok(has_plan);
    }
    book.tidy(|session| !engine.agents_where(|one| one == session).is_empty());
    let json = serde_json::to_vec(&book).unwrap_or_default();
    engine.set_setting(USED, &json)?;
    Ok(true)
}

pub(super) fn carry(engine: &Engine, from: &str, to: &str) -> Result<(), EngineError> {
    let mut book = load(engine);
    let before = book.clone();
    book.carry(from, to);
    if book == before {
        return Ok(());
    }
    let json = serde_json::to_vec(&book).unwrap_or_default();
    engine.set_setting(USED, &json)
}

/// For the chat with one agent and its settings.
pub(crate) fn spent(engine: &Engine, session: &str) -> AgentSpent {
    let mut book = load(engine);
    let day = book.days.remove(session);
    AgentSpent {
        context: book.context.remove(session),
        talk: book.talks.remove(session).unwrap_or_default(),
        today: day
            .filter(|(day, _)| *day == today())
            .map_or_else(Spending::default, |(_, spending)| spending),
        all: book
            .agents
            .remove(session)
            .map_or_else(Spending::default, |(_, spending)| spending),
    }
}

/// What this machine counted in a room.
pub(crate) fn facts(engine: &Engine) -> UsedFacts {
    let book = load(engine);
    let mut facts = UsedFacts {
        gone: book.gone,
        tasks: book.tasks,
        plans: plans::facts(engine),
        ..UsedFacts::default()
    };
    for (session, context) in book.context {
        if let Some(name) = engine.agents_where(|one| *one == session).pop() {
            facts.context.insert(name, context);
        }
    }
    for (session, talk) in book.talks {
        let name = engine.agents_where(|one| *one == session).pop();
        if let Some((name, cost)) = name.zip(talk.cost) {
            facts.talks.insert(name, cost);
        }
    }
    for (session, (_, spending)) in book.agents {
        match engine.agents_where(|one| *one == session).pop() {
            Some(name) => facts.agents.entry(name).or_default().add(&spending),
            None => facts.gone.add(&spending),
        }
    }
    facts
}

#[cfg(test)]
#[path = "used_tests.rs"]
mod tests;
