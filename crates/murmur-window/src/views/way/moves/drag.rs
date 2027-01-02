//! A task in the air: what is under the pointer, where it can go, and what goes along.

use super::*;

const LONG_PRESS: f64 = 0.38;
const MOUSE_STARTS: f32 = 6.0;
const FINGER_SLIPS: f32 = 10.0;
/// What egui takes for a click when nothing is lifted, in seconds.
const CLICK: f64 = 0.8;
/// From an edge of the list, where it scrolls along.
const EDGE: f32 = 50.0;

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
    /// The menu opened with a key, and its first entry has no focus yet.
    takes_focus: bool,
}

impl Lifted {
    pub(super) fn menu(key: &str, at: Pos2) -> Self {
        Self {
            key: key.to_owned(),
            from: at,
            at,
            since: 0.0,
            is_touch: false,
            is_up: false,
            has_moved: false,
            is_menu: true,
            takes_focus: false,
        }
    }

    /// The menu that a key opened, which the keys go on in.
    pub(super) fn by_key(key: &str, at: Pos2) -> Self {
        Self {
            takes_focus: true,
            ..Self::menu(key, at)
        }
    }

    pub fn is_menu(&self) -> bool {
        self.is_menu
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

impl App {
    /// Follows the pointer before the view is drawn, with what the last frame showed.
    pub(crate) fn watch_tasks(&mut self, ctx: &Context) {
        let last = drawn(ctx, std::mem::take);
        let is_free = self.overlay.is_none() && !self.drag.active;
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
                self.notices.refused(words);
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
        let Some(held) = &mut self.board.lifted else {
            return;
        };
        let takes_focus = std::mem::take(&mut held.takes_focus);
        let (key, at, is_menu) = (held.key.clone(), held.at, held.is_menu);
        let (is_up, is_touch) = (held.is_up, held.is_touch);
        let Some(task) = known(self, &key) else {
            return self.let_task_go(ctx);
        };
        let moves = of(&task);
        if is_menu {
            let mut is_open = true;
            let chosen = entries(self, &task, &moves, |all| {
                kit::actions_at(ctx, at, &mut is_open, takes_focus, all, |_| {})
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
                let words = format!("{} {}", task.key, text::plain_line(&task.title, 40));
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
