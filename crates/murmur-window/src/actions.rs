//! What can be done from anywhere, in one list: the palette finds it by its name,
//! the keys run it and the help lists them. A new action is one more row here, and
//! one in `actions.js` of the page, where the same names are in the same order.

use eframe::egui::Context;
use murmur_core::{EVERYBODY, Recipient};
use murmur_proto::{ContextOf, Request, UpdateAsk};

use crate::{
    action::Action,
    app::{App, View},
    icons,
    inbox::key_of,
    keys,
    logs::Tab,
    model::Connection,
    overlays::{
        Overlay, accept::Accept, files::FilePicker, finder::Finder, on_phone::OnPhone, pin,
        room::What, share_text::ShareText, task::TaskSheet,
    },
    prefs::Look,
    seek::Part,
    views::home,
};

pub struct Deed {
    pub name: &'static str,
    /// More words to find it by.
    pub words: &'static str,
    pub icon: &'static str,
    /// The keys, those apart by a space do the same. Empty if there are none.
    pub keys: &'static str,
    /// Whether it is offered now.
    pub may: fn(&App) -> bool,
    /// What needs the PIN asks for it itself.
    pub run: fn(&mut App, &Context),
}

fn always(_: &App) -> bool {
    true
}

/// Whether something can be changed in the shown room.
fn may_work(app: &App) -> bool {
    let status = app.model.status.as_ref();
    app.model.blocked().is_none() && status.is_some_and(|status| status.room.is_some())
}

fn is_online(app: &App) -> bool {
    app.model.blocked().is_none()
}

fn may_write_task(app: &App) -> bool {
    let is_on = app
        .model
        .settings()
        .is_some_and(|now| !now.projects.is_empty());
    let has_plane = app.model.status.as_ref().is_some_and(|s| s.plane.is_some());
    may_work(app) && has_plane && is_on
}

const fn deed(
    (name, words): (&'static str, &'static str),
    icon: &'static str,
    keys: &'static str,
    may: fn(&App) -> bool,
    run: fn(&mut App, &Context),
) -> Deed {
    Deed {
        name,
        words,
        icon,
        keys,
        may,
        run,
    }
}

pub const ACTIONS: [Deed; 30] = [
    deed(
        ("New message", "write send"),
        icons::CHAT_TEXT,
        "n alt+n",
        always,
        |app, _| app.overlay = Some(Overlay::Finder(Finder::write())),
    ),
    deed(
        ("Open the router", "chat find agent room who gets"),
        icons::TREE_STRUCTURE,
        "",
        |app| app.router_info().is_on(),
        |app, _| app.go(View::Router),
    ),
    deed(
        ("New task", "write work"),
        icons::CHECK_SQUARE,
        "",
        may_write_task,
        |app, _| app.overlay = Some(Overlay::Task(Box::new(TaskSheet::new_task(&app.here())))),
    ),
    deed(
        ("Search messages, tasks and files", "find text words look"),
        icons::MAGNIFYING_GLASS,
        "alt+f",
        always,
        |app, _| app.open_seek(None, Part::Find),
    ),
    deed(
        ("See what was decided", "history log audit past who allowed"),
        icons::CLOCK,
        "",
        always,
        |app, _| app.open_seek(None, Part::Past),
    ),
    deed(
        ("See who did what", "tasks agents steps history by day"),
        icons::CHECK_SQUARE,
        "",
        always,
        |app, _| app.open_who_did_what(),
    ),
    deed(
        (
            "See what murmur did",
            "log logs events error why gone reach connection",
        ),
        icons::CLOCK,
        "",
        is_online,
        |app, _| app.open_log(Tab::Events, None),
    ),
    deed(
        ("Message all agents", "everybody"),
        icons::USERS_THREE,
        "",
        |app| app.model.agents().next().is_some(),
        |app, _| {
            if let Ok(all) = EVERYBODY.parse() {
                app.open(Recipient::Group(all));
            }
        },
    ),
    deed(
        ("Go to what waits for you", "answer allow deny"),
        icons::BELL_RINGING,
        "o",
        |app| !home::all(app).is_empty(),
        |app, _| {
            let first = home::all(app).first().map(key_of);
            keys::open_card(app, first);
        },
    ),
    deed(
        ("New agent", "start claude open run"),
        icons::PLUS,
        "",
        may_work,
        |app, _| app.new_agent(),
    ),
    deed(
        ("Add agents", "claude session member"),
        icons::ROBOT,
        "",
        may_work,
        |app, _| app.choose_members(),
    ),
    deed(
        ("Move an agent to a room", "drag another"),
        icons::ARROWS_LEFT_RIGHT,
        "m",
        may_work,
        |app, ctx| app.move_near(ctx),
    ),
    deed(
        ("New room", "create"),
        icons::STACK,
        "",
        is_online,
        |app, _| app.edit_room(What::Create),
    ),
    deed(
        ("Join a room", "password"),
        icons::SIGN_IN,
        "",
        is_online,
        |app, _| app.edit_room(What::Join),
    ),
    deed(
        ("Accept an invitation", "code join"),
        icons::SIGN_IN,
        "",
        is_online,
        |app, _| {
            let accept = Accept::new(app.model.status.as_deref());
            pin::before(app, Overlay::Accept(accept));
        },
    ),
    deed(
        (
            "Open the page on a phone",
            "device browser address code sign in",
        ),
        icons::QR_CODE,
        "",
        may_work,
        |app, _| {
            if let Some(status) = app.model.status.clone() {
                let sheet = OnPhone::new(status.phones.clone());
                app.overlay = Some(Overlay::OnPhone(sheet));
            }
        },
    ),
    deed(
        ("Share a text", "clipboard copy paste phone link code"),
        icons::TEXT_T,
        "",
        may_work,
        |app, _| app.overlay = Some(Overlay::ShareText(ShareText::default())),
    ),
    deed(
        ("Share files", "clipboard upload"),
        icons::PAPERCLIP,
        "",
        may_work,
        |app, ctx| app.overlay = Some(Overlay::Files(FilePicker::share(ctx))),
    ),
    deed(
        ("Update every machine", "version install"),
        icons::DOWNLOAD_SIMPLE,
        "",
        may_work,
        |app, _| {
            let machines = Vec::new();
            app.act(Action::Update(None), Request::Update { machines });
        },
    ),
    deed(
        ("Look for new versions", "update"),
        icons::ARROWS_CLOCKWISE,
        "",
        may_work,
        |app, _| {
            app.act(Action::CheckUpdates, Request::Updates(UpdateAsk::Check));
        },
    ),
    deed(
        ("Pause sounds", "mute quiet silence notification hour"),
        icons::CLOCK,
        "",
        is_online,
        |app, _| app.pause_sounds(),
    ),
    deed(
        ("Text for all agents", "context rules instructions"),
        icons::FILE,
        "",
        may_work,
        |app, _| app.open_text(ContextOf::Global, None),
    ),
    deed(
        ("Connect Plane", "tasks"),
        icons::PLUGS,
        "",
        |app| may_work(app) && app.model.status.as_ref().is_some_and(|s| s.plane.is_none()),
        |app, _| app.go(View::Plane),
    ),
    deed(
        ("Password and machines", "log in out login logout"),
        icons::LOCK,
        "",
        may_work,
        |app, ctx| app.open_password(ctx),
    ),
    deed(
        ("Lock or unlock", "pin"),
        icons::LOCK,
        "l",
        |app| app.model.status.as_ref().is_some_and(|s| s.pin_set),
        |app, _| app.toggle_lock(),
    ),
    deed(
        ("Dismiss the shown problem", "error"),
        icons::X,
        "x",
        // While nothing is connected the line says only that, so nothing unseen goes.
        |app| {
            let is_offline = matches!(app.model.connection, Connection::Offline(_));
            let has_problem = !is_offline && !app.notices.problems.is_empty();
            has_problem || !app.notices.warnings.is_empty()
        },
        |app, _| app.dismiss(),
    ),
    deed(
        ("Connect again now", "reconnect"),
        icons::PLUGS,
        "alt+r",
        |app| !matches!(app.model.connection, Connection::Online),
        |app, _| app.link.retry(),
    ),
    deed(
        ("Use the dark theme", "colours"),
        icons::MOON,
        "",
        |app| app.prefs.theme != Look::Dark,
        |app, ctx| app.use_theme(ctx, Look::Dark),
    ),
    deed(
        ("Use the light theme", "colours"),
        icons::SUN,
        "",
        |app| app.prefs.theme != Look::Light,
        |app, ctx| app.use_theme(ctx, Look::Light),
    ),
    deed(
        ("Help and keyboard shortcuts", "help keys guide"),
        icons::KEYBOARD,
        "? f1",
        always,
        |app, _| app.overlay = Some(Overlay::Help),
    ),
];

/// Those that are offered now.
pub fn now(app: &App) -> impl Iterator<Item = &'static Deed> + use<'_> {
    ACTIONS.iter().filter(|deed| (deed.may)(app))
}

impl App {
    pub(crate) fn use_theme(&mut self, ctx: &Context, theme: Look) {
        self.prefs.theme = theme;
        ctx.set_theme(theme);
        self.save_prefs();
    }
}
