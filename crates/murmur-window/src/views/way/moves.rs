//! Moving a task to another stage: with the mouse, with a finger after a long press, with
//! its menu, or with the keyboard. All of them do the same as the buttons on its page.

use eframe::egui::{
    Area, Color32, Context, CornerRadius, Frame, Id, Key, Margin, Modifiers, Order, PointerButton,
    Popup, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2, vec2,
};
use murmur_proto::{Failure, Request, Stage, TaskInfo, TaskState};

use crate::{
    action::Action,
    app::{App, View},
    board::Part,
    flow, icons,
    kit::{self, Entry},
    overlays::{Overlay, ask_first::AskFirst},
    text::one_line,
    theme::{self, Palette, Tone},
    views::{
        task_acts::{self, Act},
        task_card,
    },
};

const LONG_PRESS: f64 = 0.38;
const MOUSE_STARTS: f32 = 6.0;
const FINGER_SLIPS: f32 = 10.0;
/// What egui takes for a click when nothing is lifted, in seconds.
const CLICK: f64 = 0.8;
/// From an edge of the list, where it scrolls along.
const EDGE: f32 = 50.0;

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
                changes: vec![[one_line(&task.title, 100), from, "Done".into()]],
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
        fitting.last()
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

/// A task under the pressed pointer, or whose menu is open.
pub struct Lifted {
    key: String,
    from: Pos2,
    at: Pos2,
    since: f64,
    is_touch: bool,
    is_up: bool,
    has_moved: bool,
    is_menu: bool,
}

impl Lifted {
    fn menu(key: &str, at: Pos2) -> Self {
        Self {
            key: key.to_owned(),
            from: at,
            at,
            since: 0.0,
            is_touch: false,
            is_up: false,
            has_moved: false,
            is_menu: true,
        }
    }

    pub fn is_up(&self) -> bool {
        self.is_up
    }
}

/// What was drawn, to find what is under the pointer.
#[derive(Clone, Default)]
struct Drawn {
    tasks: Vec<(Rect, String)>,
    stages: Vec<(Rect, Stage)>,
}

fn drawn<R>(ctx: &Context, change: impl FnOnce(&mut Drawn) -> R) -> R {
    ctx.data_mut(|data| change(data.get_temp_mut_or_default(Id::unique("shown tasks"))))
}

pub fn task_shown(ui: &Ui, rect: Rect, key: &str) {
    let rect = rect.intersect(ui.clip_rect());
    if rect.is_positive() {
        drawn(ui.ctx(), |drawn| drawn.tasks.push((rect, key.to_owned())));
    }
}

/// The same for a stage. While a task is in the air it says whether that can go here.
pub fn stage_shown(ui: &Ui, rect: Rect, stage: Stage) {
    drawn(ui.ctx(), |drawn| {
        drawn.stages.push((rect.intersect(ui.clip_rect()), stage));
    });
}

fn known(app: &App, key: &str) -> Option<TaskInfo> {
    let flows = app.board.flows.known.as_ref()?;
    let mut all = flows.projects.iter().flat_map(flow::tasks);
    all.find(|task| task.info.key == key)
        .map(|task| task.info.clone())
}

impl App {
    /// Follows the pointer before the view is drawn, with what the last frame showed.
    pub(crate) fn watch_tasks(&mut self, ctx: &Context) {
        let last = drawn(ctx, std::mem::take);
        let is_free = self.overlay.is_none() && !self.herdr.is_open && !self.drag.active;
        if !is_free || self.view != View::Tasks || self.board.part != Part::Way {
            self.let_task_go(ctx);
        } else if self.board.lifted.is_none() {
            self.press_task(ctx, &last);
        } else {
            self.follow_task(ctx, &last);
        }
    }

    fn let_task_go(&mut self, ctx: &Context) {
        if self.board.lifted.take().is_some_and(|one| one.is_up) {
            ctx.options_mut(|options| options.input_options.max_click_duration = CLICK);
        }
    }

    fn press_task(&mut self, ctx: &Context, last: &Drawn) {
        let (is_pressed, at, now, is_touch) = ctx.input(|input| {
            let pointer = &input.pointer;
            let is_pressed = pointer.button_pressed(PointerButton::Primary);
            let at = pointer.interact_pos();
            (is_pressed, at, input.time, input.any_touches())
        });
        let Some(at) = at.filter(|_| is_pressed && !Popup::is_any_open(ctx)) else {
            return;
        };
        let is_view = ctx
            .layer_id_at(at)
            .is_none_or(|layer| layer.order == Order::Background);
        let Some((_, key)) = last
            .tasks
            .iter()
            .find(|(rect, _)| is_view && rect.contains(at))
        else {
            return;
        };
        let can_go = known(self, key).is_some_and(|task| !of(&task).is_empty());
        if can_go && task_card::blocked(self, &self.here(), key).is_none() {
            self.board.lifted = Some(Lifted {
                since: now,
                is_touch,
                is_menu: false,
                ..Lifted::menu(key, at)
            });
        }
    }

    fn follow_task(&mut self, ctx: &Context, last: &Drawn) {
        let Some(held) = &mut self.board.lifted else {
            return;
        };
        if held.is_menu {
            return;
        }
        let (is_down, at, now) = ctx.input(|input| {
            let pointer = &input.pointer;
            (pointer.primary_down(), pointer.latest_pos(), input.time)
        });
        held.at = at.unwrap_or(held.at);
        let far = held.at.distance(held.from);
        held.has_moved |= far > FINGER_SLIPS;
        if !held.is_up {
            let rests = now - held.since;
            // A finger that moves at once scrolls.
            if !is_down || held.is_touch && held.has_moved {
                return self.let_task_go(ctx);
            }
            let is_ready = match held.is_touch {
                true => rests >= LONG_PRESS,
                false => far > MOUSE_STARTS,
            };
            if !is_ready {
                if held.is_touch {
                    let left = std::time::Duration::from_secs_f64((LONG_PRESS - rests).max(0.0));
                    ctx.request_repaint_after(left);
                }
                return;
            }
            held.is_up = true;
            // Its end is no click then.
            ctx.options_mut(|options| options.input_options.max_click_duration = 0.0);
        }
        ctx.stop_dragging();
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            return self.let_task_go(ctx);
        }
        if !is_down {
            self.drop_task(ctx, last);
        }
    }

    fn drop_task(&mut self, ctx: &Context, last: &Drawn) {
        let Some(held) = self.board.lifted.take() else {
            return;
        };
        ctx.options_mut(|options| options.input_options.max_click_duration = CLICK);
        if held.is_touch && !held.has_moved {
            self.board.lifted = Some(Lifted::menu(&held.key, held.at));
            return;
        }
        let over = last.stages.iter().find(|(rect, _)| rect.contains(held.at));
        let (Some((_, over)), Some(task)) = (over, known(self, &held.key)) else {
            return;
        };
        if *over == flow::stage_of(&task) {
            return;
        }
        match of(&task).into_iter().find(|one| one.to == *over) {
            None => {
                let words = format!("{} cannot go there now", task.key);
                self.notices.done(words, None);
            }
            Some(Move { why: Some(why), .. }) => {
                let title = format!("{} cannot begin yet", task.key);
                let failure = Failure {
                    code: "window.checks".into(),
                    message: why,
                    why: "the checks of this project hold it back".into(),
                    fix: "open the task, and do what it says".into(),
                };
                self.notices.problem(title, failure);
            }
            Some(one) => run(self, ctx, &task, Chosen::Do(one.act)),
        }
    }

    /// What is in the air, the places for it, and the menu of a task, above the view.
    pub(crate) fn show_lifted(&mut self, ctx: &Context) {
        let Some(held) = &self.board.lifted else {
            return;
        };
        let (key, at, is_menu) = (held.key.clone(), held.at, held.is_menu);
        let (is_up, is_touch) = (held.is_up, held.is_touch);
        let Some(task) = known(self, &key) else {
            return self.let_task_go(ctx);
        };
        let moves = of(&task);
        if is_menu {
            let mut is_open = true;
            let chosen = entries(self, &task, &moves, |all| {
                kit::actions_at(ctx, at, &mut is_open, all)
            });
            if !is_open || chosen.is_some() {
                self.board.lifted = None;
            }
            if let Some(place) = chosen {
                run(self, ctx, &task, self::at(&moves, place));
            }
        } else if is_up {
            places(ctx, &task, &moves, at);
            ghost(ctx, &task, at, is_touch);
        }
    }
}

/// Where it can go, and where not.
fn places(ctx: &Context, task: &TaskInfo, moves: &[Move], at: Pos2) {
    let layer = eframe::egui::LayerId::new(Order::Middle, Id::unique("places for a task"));
    let painter = ctx.layer_painter(layer);
    let p = Palette::pick(ctx.global_style().visuals.dark_mode);
    let stages = drawn(ctx, |drawn| drawn.stages.clone());
    for (rect, stage) in stages {
        let is_possible = moves.iter().any(|one| one.to == stage && one.why.is_none());
        let around = rect.expand(6.0);
        if is_possible {
            let round = CornerRadius::same(theme::RADIUS);
            if rect.contains(at) {
                painter.rect_filled(around, round, p.accent.gamma_multiply(0.12));
            }
            let line = Stroke::new(2.0, p.accent);
            painter.rect_stroke(around, round, line, StrokeKind::Inside);
        } else if stage != flow::stage_of(task) {
            let over = p.page.gamma_multiply(0.55);
            painter.rect_filled(around, CornerRadius::ZERO, over);
        }
    }
}

fn ghost(ctx: &Context, task: &TaskInfo, at: Pos2, is_touch: bool) {
    // A finger hides what is below it.
    let by = if is_touch {
        vec2(-40.0, -64.0)
    } else {
        Vec2::splat(12.0)
    };
    let area = Area::new(Id::unique("lifted task"))
        .order(Order::Tooltip)
        .interactable(false)
        .fixed_pos(at + by);
    area.show(ctx, |ui| {
        let p = Palette::of(ui);
        let frame = Frame::new()
            .fill(p.raised)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(14, 10))
            .stroke(Stroke::new(1.0, Color32::TRANSPARENT));
        frame.show(ui, |ui| {
            ui.set_max_width(290.0);
            ui.horizontal(|ui| {
                kit::icon(ui, icons::CHECK_SQUARE, theme::ICON_LIST, Tone::Accent);
                let words = format!("{} {}", task.key, one_line(&task.title, 40));
                kit::text(ui, words, theme::medium(theme::BODY), None);
            });
        });
    });
}

/// Scrolls the list along while a task is held at its edge.
pub fn scroll(app: &App, ui: &Ui) {
    let Some(held) = app.board.lifted.as_ref().filter(|held| held.is_up) else {
        return;
    };
    let seen = ui.clip_rect();
    let by = match held.at.y {
        y if y < seen.top() + EDGE => 12.0,
        y if y > seen.bottom() - EDGE => -12.0,
        _ => return,
    };
    ui.scroll_with_delta(vec2(0.0, by));
    ui.ctx().request_repaint();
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
