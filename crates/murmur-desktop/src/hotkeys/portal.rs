//! Hotkeys through the desktop portal, which KDE, Hyprland and others offer on
//! Wayland. The desktop shows the Human which keys murmur would like, and they
//! can change them there. The keys work while the connection is open.

use std::{collections::HashMap, future::poll_fn, pin::Pin};

use zbus::{
    Connection, Message, OwnedObjectPath, OwnedVariant, Proxy, Variant,
    export::futures_core::Stream, proxy::SignalStream,
};

use super::{Action, Hotkeys};
use crate::DesktopError;

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST: &str = "org.freedesktop.portal.Request";
/// The name of murmur's `.desktop` file, by which desktops know it.
pub const APP: &str = "murmur";

type Options<'a> = HashMap<&'a str, Variant<'a>>;
type Results = HashMap<String, OwnedVariant>;

fn failed(error: impl std::fmt::Display) -> DesktopError {
    DesktopError::Hotkeys(format!("the desktop's portal: {error}"))
}

/// Asks for the hotkeys and calls `pressed` for each press, until the
/// connection to the desktop ends. `ready` is called once they work, with what
/// the desktop calls the keys.
pub fn listen(
    hotkeys: &Hotkeys,
    ready: impl FnOnce(Vec<(Action, String)>),
    pressed: impl Fn(Action),
) -> Result<(), DesktopError> {
    hotkeys.validate()?;
    zbus::block_on(async {
        let connection = Connection::session().await.map_err(failed)?;
        register(&connection).await;
        let portal = Proxy::new(&connection, SERVICE, PATH, SHORTCUTS).await;
        let portal = portal.map_err(failed)?;
        let mut events = portal.receive_all_signals().await.map_err(failed)?;
        let options = Options::from([("session_handle_token", Variant::from("murmur"))]);
        let session = ask(&connection, "murmur_session", options, async |o| {
            portal.call("CreateSession", &(o,)).await
        });
        let session = session.await?;
        let session = session.get("session_handle").ok_or("no session");
        let session = String::try_from(session.map_err(failed)?.clone()).map_err(failed)?;
        let session = OwnedObjectPath::try_from(session).map_err(failed)?;
        let wanted: Vec<(&str, Options<'_>)> = Action::ALL
            .into_iter()
            .map(|action| {
                let trigger = hotkeys.get(action).for_portal();
                let about = Options::from([
                    ("description", Variant::from(action.title())),
                    ("preferred_trigger", Variant::from(trigger)),
                ]);
                (action.id(), about)
            })
            .collect();
        let bound = ask(&connection, "murmur_bind", Options::new(), async |o| {
            let arguments = (&session, &wanted, "", o);
            portal.call("BindShortcuts", &arguments).await
        });
        let bound = names(&bound.await?);
        if bound.is_empty() {
            return Err(DesktopError::Hotkeys(
                "your desktop was asked for the keys, and none were allowed".into(),
            ));
        }
        ready(bound);
        while let Some(event) = next(&mut events).await {
            let header = event.header();
            if header
                .member()
                .is_none_or(|name| name.as_str() != "Activated")
            {
                continue;
            }
            let body = event.body();
            let Ok((from, id, ..)) = body.deserialize::<(OwnedObjectPath, String, u64, Results)>()
            else {
                continue;
            };
            let action = Action::ALL.into_iter().find(|action| action.id() == id);
            if let Some(action) = action.filter(|_| from == session) {
                pressed(action);
            }
        }
        Err(failed("the connection ended"))
    })
}

/// Says who is asking. Older portals find out themselves, or do not care.
async fn register(connection: &Connection) {
    let registry = Proxy::new(
        connection,
        SERVICE,
        PATH,
        "org.freedesktop.host.portal.Registry",
    );
    if let Ok(registry) = registry.await {
        let _: zbus::Result<()> = registry.call("Register", &(APP, Options::new())).await;
    }
}

/// Makes a call whose result arrives later, as a signal of an object of its own.
async fn ask(
    connection: &Connection,
    token: &'static str,
    mut options: Options<'_>,
    call: impl AsyncFnOnce(Options<'_>) -> zbus::Result<OwnedObjectPath>,
) -> Result<Results, DesktopError> {
    let name = connection.unique_name().ok_or("no name").map_err(failed)?;
    let sender = name.trim_start_matches(':').replace('.', "_");
    let path = format!("{PATH}/request/{sender}/{token}");
    // Listened to first, so that a quick answer is not missed.
    let request = Proxy::new(connection, SERVICE, path, REQUEST).await;
    let request = request.map_err(failed)?;
    let mut answers = request.receive_signal("Response").await.map_err(failed)?;
    options.insert("handle_token", Variant::from(token));
    call(options).await.map_err(failed)?;
    let answer = next(&mut answers)
        .await
        .ok_or("no answer")
        .map_err(failed)?;
    let (code, results): (u32, Results) = answer.body().deserialize().map_err(failed)?;
    match code {
        0 => Ok(results),
        _ => Err(DesktopError::Hotkeys(
            "you or your desktop did not allow the keys".into(),
        )),
    }
}

async fn next(signals: &mut SignalStream<'_>) -> Option<Message> {
    poll_fn(|cx| Pin::new(&mut *signals).poll_next(cx)).await
}

/// The keys as the desktop describes them.
fn names(results: &Results) -> Vec<(Action, String)> {
    let shortcuts = results.get("shortcuts").cloned();
    let shortcuts = shortcuts.and_then(|list| Vec::<(String, Results)>::try_from(list).ok());
    let shortcuts = shortcuts.unwrap_or_default().into_iter();
    shortcuts
        .filter_map(|(id, about)| {
            let action = Action::ALL.into_iter().find(|action| action.id() == id)?;
            let keys = about.get("trigger_description").cloned();
            let keys = keys.and_then(|keys| String::try_from(keys).ok());
            Some((action, keys.unwrap_or_default()))
        })
        .collect()
}
