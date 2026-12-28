//! Reads the work of an agent in the window.

use egui_kittest::kittest::Queryable;
use murmur_proto::{Actor, Request, WorkAsk};

use super::{
    State, data,
    stage::Stage,
    work::{self, Line, Work, said},
};

const SIZE: (f32, f32) = (1120.0, 740.0);
const AGENT: &str = "api-refactor@desk";

pub fn with(lines: Vec<Line>) -> State {
    let mut state = data::busy();
    state.status.approvals.clear();
    state.history.clear();
    state.work = Work {
        transcripts: [(None, Vec::new())].into(),
        refuse: None,
    };
    work::more(&mut state.work, lines);
    state
}

pub fn opened(state: State) -> Stage {
    let mut stage = Stage::new(Some(state), SIZE);
    stage.open_work(AGENT);
    stage
}

pub fn asked(stage: &Stage) -> Vec<WorkAsk> {
    let work = |request| match request {
        Request::Work(ask) => Some(ask),
        _ => None,
    };
    stage.seen().into_iter().filter_map(work).collect()
}

pub fn add(stage: &Stage, lines: Vec<Line>) {
    let daemon = stage.daemon.as_ref().unwrap();
    daemon.change(|state| work::more(&mut state.work, lines));
}

pub fn text(n: usize) -> Line {
    said(Actor::Agent, "", &format!("Answer number {n}."))
}

/// How many entries of transcripts the window holds.
pub fn kept(stage: &Stage) -> usize {
    stage.window.state().as_ref().unwrap().work_entries()
}

/// How far down a text is.
pub fn top(stage: &Stage, text: &str) -> f32 {
    stage.window.get_by_label_contains(text).rect().top()
}
