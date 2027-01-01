//! Moving a task to another stage: with the mouse, with a finger after a long press, with
//! its menu, or with the keyboard. All of them do the same as the buttons on its page.

use eframe::egui::{
    Area, Color32, Context, CornerRadius, Frame, Id, Key, Margin, Modifiers, Order, PointerButton,
    Popup, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2, vec2,
};
use murmur_proto::{Failure, Request, Stage, TaskInfo, TaskState};

mod drag;

pub use drag::{Lifted, scroll, stage_shown, task_shown};

use crate::{
    action::Action,
    app::{App, View},
    board::Part,
    flow, icons,
    kit::{self, Entry},
    overlays::{Overlay, ask_first::AskFirst},
    text,
    theme::{self, Palette, Tone},
    views::{
        task_acts::{self, Act},
        task_card,
    },
};

/// One way to go on with a task, and where that leads.
pub struct Move {
    pub to: Stage,
    pub act: Act,
    /// Why it cannot be now.
    pub why: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chosen {
    Open,
    Do(Act),
}

/// The stages that a task can go to now.
pub fn of(task: &TaskInfo) -> Vec<Move> {
    if task.place.goal {
        return Vec::new();
    }
    let may: &[(Stage, Act)] = match task.state {
        TaskState::Later => &[(Stage::ToDo, Act::ToDo)],
        TaskState::ToDo => &[
            (Stage::Later, Act::Later),
            (Stage::InWork, Act::Give),
            (Stage::Done, Act::Accept),
        ],
        TaskState::InWork => &[(Stage::ToDo, Act::Stop), (Stage::Done, Act::Accept)],
        TaskState::Review => &[(Stage::InWork, Act::GiveBack), (Stage::Done, Act::Accept)],
        TaskState::Done => &[(Stage::ToDo, Act::ToDo)],
        TaskState::Cancelled => &[],
    };
    let is_asked = task_acts::is_asked(task);
    may.iter()
        .filter(|(_, act)| *act != Act::Stop || task.worker.is_some())
        .map(|(to, act)| Move {
            to: *to,
            act: *act,
            why: match act {
                Act::Give if is_asked => Some("Allow it first, on its page".into()),
                Act::Give => task.place.not_ready.clone(),
                _ => None,
            },
        })
        .collect()
}

fn word(act: Act) -> &'static str {
    match act {
        Act::Stop => "Take it back to To do",
        Act::GiveBack => "Give it back",
        Act::Accept => "Finish it",
        other => other.word(TaskState::ToDo),
    }
}

/// The row of a task on the way.
pub fn id(key: &str) -> Id {
    Id::unique(("task on its way", key))
}

fn entries<T>(
    app: &App,
    task: &TaskInfo,
    moves: &[Move],
    show: impl FnOnce(&[Entry<'_>]) -> T,
) -> T {
    let room = app.here();
    let blocked = task_card::blocked(app, &room, &task.key);
    let about = moves
        .iter()
        .map(|one| format!("It comes into {}.", one.to.word()));
    let about: Vec<_> = about.collect();
    let all = moves.iter().zip(&about).map(|(one, about)| Entry {
        glyph: flow::look(one.to).icon,
        name: word(one.act),
        about,
        blocked: one.why.as_deref().or(blocked),
    });
    let open = Entry {
        glyph: icons::CHECK_SQUARE,
        name: "Open the task",
        about: "All that is known about it.",
        blocked: None,
    };
    show(&all.chain([open]).collect::<Vec<_>>())
}

fn at(moves: &[Move], place: usize) -> Chosen {
    moves
        .get(place)
        .map_or(Chosen::Open, |one| Chosen::Do(one.act))
}

pub fn menu(app: &App, ui: &mut Ui, task: &TaskInfo, moves: &[Move]) -> Option<Chosen> {
    let name = format!("Move {}", task.key);
    let chosen = entries(app, task, moves, |all| {
        kit::action_menu(ui, "move", &name, all)
    });
    chosen.map(|place| at(moves, place))
}

pub fn run(app: &mut App, ctx: &Context, task: &TaskInfo, chosen: Chosen) {
    let room = app.here();
    match chosen {
        Chosen::Open => app.open_task(ctx, &room, &task.key),
        Chosen::Do(Act::Accept) => {
            let Some(ask) = Act::Accept.ask(&task.key, "", None, false) else {
                return;
            };
            let action = Action::Task {
                key: Some(task.key.clone()),
                said: Act::Accept.done(),
            };
            let title = "Is this task finished?".to_owned();
            let from = task.state.word().to_owned();
            app.overlay = Some(Overlay::AskFirst(Box::new(AskFirst {
                changes: vec![[text::plain_line(&task.title, 100), from, "Done".into()]],
                rest: Some("the result and the talk about it. You can open the task again."),
                is_danger: false,
                ..AskFirst::new(title, "Finish", action, Request::Task(ask))
            })));
        }
        Chosen::Do(act) => task_card::start(app, &room, task, act),
    }
}

/// What a key does with the marked task.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Menu,
    On,
    Back,
}

/// Whether a task on the way has the focus. It stays while a sheet is open above.
pub fn is_marked(app: &App) -> bool {
    app.view == View::Tasks && app.board.part == Part::Way && app.board.marked.is_some()
}

/// M opens the menu, and the arrows with Alt move it at once.
pub fn press(app: &mut App, ctx: &Context, how: Press) -> bool {
    let key = app.board.marked.clone();
    let Some(task) = key.and_then(|key| known(app, &key)) else {
        return false;
    };
    let moves = of(&task);
    if how == Press::Menu {
        let place = ctx.read_response(id(&task.key));
        let place = place.map_or(Pos2::ZERO, |row| row.rect.left_bottom());
        app.board.lifted = Some(Lifted::menu(&task.key, place));
        return true;
    }
    let is_on = how == Press::On;
    let now = flow::stage_of(&task);
    let mut fitting = moves.iter().filter(|one| (one.to > now) == is_on);
    let next = if is_on {
        fitting.next()
    } else {
        fitting.next_back()
    };
    let blocked = task_card::blocked(app, &app.here(), &task.key);
    let why = match (next, is_on) {
        (None, true) => Some("It cannot go further now"),
        (None, false) => Some("It cannot go back now"),
        (Some(one), _) => one.why.as_deref().or(blocked),
    };
    match (why, next) {
        (Some(why), _) => app.notices.done(why.to_owned(), None),
        (None, Some(one)) => run(app, ctx, &task, Chosen::Do(one.act)),
        _ => {}
    }
    true
}

fn known(app: &App, key: &str) -> Option<TaskInfo> {
    let flows = app.board.flows.known.as_ref()?;
    let mut all = flows.projects.iter().flat_map(flow::tasks);
    all.find(|task| task.info.key == key)
        .map(|task| task.info.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(state: TaskState) -> TaskInfo {
        TaskInfo {
            key: "SHOP-1".into(),
            title: "Customers can pay by card".into(),
            project: "SHOP".into(),
            state,
            marks: Vec::new(),
            worker: None,
            reviewer: None,
            since: 0,
            sent: true,
            seen: String::new(),
            place: Default::default(),
        }
    }

    #[test]
    fn a_task_goes_only_where_its_page_lets_it_go() {
        for state in [
            TaskState::Later,
            TaskState::ToDo,
            TaskState::InWork,
            TaskState::Review,
            TaskState::Done,
        ] {
            let mut task = task(state);
            task.worker = "a@b".parse().ok();
            let acts = task_acts::acts_of(&task);
            for one in of(&task) {
                assert!(acts.contains(&one.act), "{state:?} {:?}", one.act);
                assert_ne!(one.to, flow::stage_of(&task));
            }
        }
    }

    #[test]
    fn what_is_held_back_says_why() {
        let mut held = task(TaskState::ToDo);
        held.place.not_ready = Some("SHOP-2 comes first".into());
        let why = |task: &TaskInfo| {
            let give = of(task).into_iter().find(|one| one.act == Act::Give);
            give.and_then(|one| one.why)
        };
        assert_eq!(why(&held).as_deref(), Some("SHOP-2 comes first"));
        held.place.asks_first = true;
        assert_eq!(why(&held).as_deref(), Some("Allow it first, on its page"));
        held.place.goal = true;
        assert!(of(&held).is_empty());
        // Without a worker nobody stops.
        let in_work = of(&task(TaskState::InWork));
        assert!(in_work.iter().all(|one| one.act != Act::Stop));
    }

    #[test]
    fn the_page_moves_with_the_same_words() {
        let page = include_str!("../../../../murmur-web/page/flow/move.js");
        for act in [
            Act::ToDo,
            Act::Later,
            Act::Give,
            Act::Stop,
            Act::GiveBack,
            Act::Accept,
        ] {
            assert!(page.contains(&format!("'{}'", word(act))), "{act:?}");
        }
    }
}
