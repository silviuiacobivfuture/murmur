//! Taking an agent to another room: with the mouse at once, with a finger after a long
//! press. The places for it then come up at the bottom. Whoever drops it is asked
//! first, see `overlays::moving`, so nothing is lost.

mod dock;
pub mod request;

use eframe::egui::{Context, Id, Key, Modifiers, Order, PointerButton, Popup, Pos2, Rect, Ui};
use murmur_core::{Address, Recipient};
use murmur_proto::{Change, PlaneId, ProjectRef, RoomInfo};

use crate::{
    app::App,
    overlays::{
        Overlay,
        moving::{MoveSheet, why_not},
    },
    people,
    views::agent_acts::{self, Menu},
};

/// How long a finger rests before it lifts an agent, in seconds.
const LONG_PRESS: f64 = 0.38;
const MOUSE_STARTS: f32 = 6.0;
const FINGER_SLIPS: f32 = 10.0;
/// What egui takes for a click when nothing is lifted, in seconds.
const CLICK: f64 = 0.8;

/// Where a lifted agent can be dropped.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Place {
    /// By its ID.
    Room(String),
    /// By its key.
    Project(String),
}

/// An agent under the pressed pointer.
struct Held {
    who: Address,
    from: Pos2,
    since: f64,
    is_touch: bool,
    is_lifted: bool,
    has_moved: bool,
    at: Pos2,
    over: Option<Place>,
}

#[derive(Default)]
pub struct Moving {
    held: Option<Held>,
    /// The open menu of an agent or a chat.
    pub menu: Option<Menu>,
    /// How far the places are scrolled, if they do not fit.
    scrolled: f32,
}

/// What was drawn, to find what is under the pointer or has the focus.
#[derive(Clone, Default)]
struct Drawn {
    agents: Vec<(Rect, Address)>,
    /// Those have a menu, and cannot be dragged.
    chats: Vec<(Rect, Recipient)>,
    rooms: Vec<(Rect, String)>,
}

fn drawn<R>(ctx: &Context, change: impl FnOnce(&mut Drawn) -> R) -> R {
    ctx.data_mut(|data| change(data.get_temp_mut_or_default(Id::unique("shown agents"))))
}

/// Forgets what the last frame showed. A key can ask for it until then.
pub fn begin(ctx: &Context) {
    drawn(ctx, |drawn| *drawn = Drawn::default());
}

/// Says that an agent is shown here, which can then be dragged and has a menu.
pub fn agent_shown(ui: &Ui, rect: Rect, who: &Address) {
    let rect = rect.intersect(ui.clip_rect());
    if rect.is_positive() {
        drawn(ui.ctx(), |drawn| drawn.agents.push((rect, who.clone())));
    }
}

/// Says that a chat is in the list here, which then has the same menu.
pub fn chat_shown(ui: &Ui, rect: Rect, with: &Recipient) {
    let rect = rect.intersect(ui.clip_rect());
    if rect.is_positive() {
        drawn(ui.ctx(), |drawn| drawn.chats.push((rect, with.clone())));
    }
}

/// The same for a room, where an agent can be dropped.
pub fn room_shown(ui: &Ui, rect: Rect, room: &str) {
    let rect = rect.intersect(ui.clip_rect());
    if rect.is_positive() {
        drawn(ui.ctx(), |drawn| drawn.rooms.push((rect, room.to_owned())));
    }
}

/// Whether nothing is above the view there.
fn is_view(ctx: &Context, at: Pos2) -> bool {
    ctx.layer_id_at(at)
        .is_none_or(|layer| layer.order == Order::Background)
}

fn agent_at(ctx: &Context, at: Pos2) -> Option<Address> {
    if !is_view(ctx, at) {
        return None;
    }
    drawn(ctx, |drawn| {
        let mut all = drawn.agents.iter().rev();
        all.find(|(rect, _)| rect.contains(at))
            .map(|(_, who)| who.clone())
    })
}

fn chat_at(ctx: &Context, at: Pos2) -> Option<Recipient> {
    if !is_view(ctx, at) {
        return None;
    }
    drawn(ctx, |drawn| {
        let it = drawn.chats.iter().find(|(rect, _)| rect.contains(at));
        it.map(|(_, with)| with.clone())
    })
}

/// What has the focus, and where it is.
fn focused_place(ctx: &Context) -> Option<(Id, Rect)> {
    let id = ctx.memory(|memory| memory.focused())?;
    Some((id, ctx.read_response(id)?.rect))
}

/// The agent or chat around a place, and whether it is in the list of chats.
fn shown_around(ctx: &Context, rect: Rect) -> Option<(Rect, Recipient, bool)> {
    // It can be cut off at the edge of what scrolls.
    let is_it = |shown: &Rect| rect.expand(1.0).contains_rect(*shown) || shown.contains_rect(rect);
    drawn(ctx, |drawn| {
        let agents = drawn.agents.iter().rev();
        let mut agents = agents.filter(|(shown, _)| is_it(shown));
        let mut chats = drawn.chats.iter().filter(|(shown, _)| is_it(shown));
        let chat = chats.next().map(|(at, with)| (*at, with.clone(), true));
        chat.or_else(|| {
            let (at, who) = agents.next()?;
            Some((*at, Recipient::Agent(who.clone()), false))
        })
    })
}

/// The agent that has the focus.
fn focused(ctx: &Context) -> Option<Address> {
    match shown_around(ctx, focused_place(ctx)?.1)? {
        (_, Recipient::Agent(who), _) => Some(who),
        _ => None,
    }
}

impl App {
    /// Whether the pointer carries something now.
    pub(crate) fn is_dragging(&self) -> bool {
        let held = self.moving.held.as_ref();
        let task = self.board.lifted.as_ref();
        self.drag.active
            || held.is_some_and(|held| held.is_lifted)
            || task.is_some_and(|task| task.is_up())
    }

    /// Follows the pointer before the view is drawn, with what the last frame showed.
    pub(crate) fn watch_moving(&mut self, ctx: &Context) {
        let is_free = self.overlay.is_none() && !self.herdr.is_open && !self.drag.active;
        if !is_free {
            self.let_go(ctx);
            self.moving.menu = None;
        } else {
            self.take_press(ctx);
            self.follow_move(ctx);
        }
    }

    fn take_press(&mut self, ctx: &Context) {
        if self.moving.held.is_some() || Popup::is_any_open(ctx) {
            return;
        }
        let (pressed, second, at, now, is_touch) = ctx.input(|input| {
            let pointer = &input.pointer;
            (
                pointer.button_pressed(PointerButton::Primary),
                pointer.button_pressed(PointerButton::Secondary),
                pointer.interact_pos(),
                input.time,
                input.any_touches(),
            )
        });
        let Some(at) = at.filter(|_| pressed || second) else {
            return;
        };
        if second {
            let chat = chat_at(ctx, at).map(|with| (with, true));
            let found = chat.or_else(|| Some((Recipient::Agent(agent_at(ctx, at)?), false)));
            self.moving.menu = found.map(|(with, in_chats)| Menu::at(with, at, in_chats));
            return;
        }
        let Some(who) = agent_at(ctx, at) else { return };
        self.moving.held = Some(Held {
            who,
            from: at,
            since: now,
            is_touch,
            is_lifted: false,
            has_moved: false,
            at,
            over: None,
        });
    }

    fn follow_move(&mut self, ctx: &Context) {
        let Some(held) = &mut self.moving.held else {
            return;
        };
        let (is_down, at, now) = ctx.input(|input| {
            let pointer = &input.pointer;
            (pointer.primary_down(), pointer.latest_pos(), input.time)
        });
        held.at = at.unwrap_or(held.at);
        let far = held.at.distance(held.from);
        held.has_moved |= far > FINGER_SLIPS;
        if !held.is_lifted {
            let rests = now - held.since;
            let is_ready = match held.is_touch {
                true => rests >= LONG_PRESS,
                false => far > MOUSE_STARTS,
            };
            // A finger that moves at once scrolls.
            if !is_down || held.is_touch && held.has_moved {
                return self.let_go(ctx);
            }
            if !is_ready {
                if held.is_touch {
                    let left = std::time::Duration::from_secs_f64((LONG_PRESS - rests).max(0.0));
                    ctx.request_repaint_after(left);
                }
                return;
            }
            held.is_lifted = true;
            self.moving.scrolled = 0.0;
            // Its end is no click then.
            ctx.options_mut(|options| options.input_options.max_click_duration = 0.0);
        }
        // What is below does not scroll along.
        ctx.stop_dragging();
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            return self.let_go(ctx);
        }
        if !is_down {
            self.drop_agent(ctx);
        }
    }

    fn let_go(&mut self, ctx: &Context) {
        if self.moving.held.take().is_some_and(|held| held.is_lifted) {
            ctx.options_mut(|options| options.input_options.max_click_duration = CLICK);
        }
    }

    fn drop_agent(&mut self, ctx: &Context) {
        let Some(held) = self.moving.held.take() else {
            return;
        };
        ctx.options_mut(|options| options.input_options.max_click_duration = CLICK);
        let Some(over) = held.over else {
            if held.is_touch && !held.has_moved {
                let who = Recipient::Agent(held.who);
                self.moving.menu = Some(Menu::at(who, held.at, false));
            }
            return;
        };
        let targets = self.targets(&held.who);
        let is_possible = |one: &Target| one.place == over && one.why.is_none();
        if !targets.iter().any(is_possible) {
            return;
        }
        match over {
            Place::Room(room) => self.open_move(Some(held.who), Some(room)),
            Place::Project(key) => self.give_project(held.who, &key),
        }
    }

    /// Opens the sheet that says what changes. Without an agent or a room, it asks for
    /// them first.
    pub(crate) fn open_move(&mut self, who: Option<Address>, room: Option<String>) {
        self.overlay = Some(Overlay::Move(Box::new(MoveSheet::new(who, room))));
    }

    /// Moves the agent that has the focus or is open, or asks for one.
    pub(crate) fn move_near(&mut self, ctx: &Context) {
        let opened = match self.opened_with() {
            Some(Recipient::Agent(who)) => Some(who),
            _ => None,
        };
        let who = focused(ctx).or(opened);
        let who = who.filter(|who| self.model.agent(who).is_some());
        self.open_move(who, None);
    }

    /// Why no agent of this machine can go anywhere.
    pub(crate) fn has_one_room(&self) -> Option<&'static str> {
        (self.rooms().len() < 2).then_some("This machine is in no other room")
    }

    /// Where an agent can go. What is not possible stays in the list and says why.
    fn targets(&self, who: &Address) -> Vec<Target> {
        let Some((machine, _)) = self.model.agent(who) else {
            return Vec::new();
        };
        let others = self.rooms().iter().filter(|room| !room.is_shown);
        let rooms = others.map(|room: &RoomInfo| Target {
            place: Place::Room(room.id.clone()),
            name: room.name.to_string(),
            mark: people::mark(room),
            about: None,
            why: why_not(machine, room),
        });
        let mut all: Vec<_> = rooms.collect();
        let settings = self.model.settings().filter(|now| now.tasks);
        let is_worker = !machine.is_foreign && !self.model.is_lead(who);
        if let Some(settings) = settings.filter(|_| is_worker && self.model.guest().is_none()) {
            let work = self.model.work_of(who);
            let now = work.and_then(|work| work.project.as_ref());
            all.extend(settings.projects.iter().map(|one| Target {
                place: Place::Project(one.key.clone()),
                name: one.key.clone(),
                mark: None,
                about: Some(crate::text::one_line(&one.name, 60)),
                why: (now == Some(&one.key)).then(|| "It is in it now".into()),
            }));
        }
        all
    }

    /// The change says itself what it does, and asks if something needs a yes.
    fn give_project(&mut self, agent: Address, key: &str) {
        let projects = self.model.settings().map(|now| &now.projects);
        let mut projects = projects.into_iter().flatten();
        if let Some(one) = projects.find(|one| one.key == key) {
            let project = Some(ProjectRef {
                id: one.id.clone(),
                key: one.key.clone(),
                review: one.review.clone().map(PlaneId),
            });
            self.propose(Change::Work { agent, project });
        }
    }

    /// The places for a lifted agent, and the menu of one, above the view.
    pub(crate) fn show_moving(&mut self, ctx: &Context) {
        if self.moving.held.as_ref().is_some_and(|held| held.is_lifted) {
            dock::show(self, ctx);
        }
        if let Some(menu) = self.moving.menu.take() {
            self.moving.menu = agent_acts::at_pointer(self, ctx, menu);
        }
    }

    /// Opens the menu of the agent or chat that has the focus, as a right click does.
    pub(crate) fn open_marked_menu(&mut self, ctx: &Context) -> bool {
        let Some((id, rect)) = focused_place(ctx) else {
            return false;
        };
        let Some((shown, with, in_chats)) = shown_around(ctx, rect) else {
            return false;
        };
        self.moving.menu = Some(Menu {
            with,
            at: shown.left_center() + eframe::egui::vec2(24.0, 0.0),
            in_chats,
            from: Some(id),
            is_shown: false,
        });
        true
    }
}

/// The entry of every menu of an agent.
pub const MOVE: &str = "Move to a room";
pub const MOVE_ABOUT: &str = "You see first what changes.";

/// Where a lifted agent can go.
struct Target {
    place: Place,
    name: String,
    /// Whose room it is, if it is another Human's.
    mark: Option<String>,
    about: Option<String>,
    why: Option<String>,
}
