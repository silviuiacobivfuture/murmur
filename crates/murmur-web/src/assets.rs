//! The page, compiled into the binary.

use std::sync::LazyLock;

use hyper::{
    HeaderMap,
    header::{CACHE_CONTROL, HeaderValue},
    http::request::Parts,
};

use crate::{
    agents, backup, chat, context, disk, drive, extra, flow, herdr, inbox, inside, log, machines,
    map, more, nets, own, parts, persons, plane,
    respond::{Response, bytes, cached},
    seek, settings, share, sheets,
    short::{short_style, without_comments},
    sounds,
    squeeze::Lasting,
    viewer, ways, work, work_limits,
};

/// One script, so that the page needs few round trips. Its files have the same
/// parts as the window's. Only `dom.js` must be first and `start.js`, which runs
/// the page, last.
const SCRIPT: &str = concat!(
    include_str!("../page/dom.js"),
    include_str!("../page/text.js"),
    include_str!("../page/naming.js"),
    include_str!("../page/icons.js"),
    include_str!("../page/pictures.js"),
    include_str!("../page/look.js"),
    include_str!("../page/prefs.js"),
    include_str!("../page/people.js"),
    include_str!("../page/rooms.js"),
    include_str!("../page/kept.js"),
    include_str!("../page/net.js"),
    include_str!("../page/passes.js"),
    include_str!("../page/model.js"),
    include_str!("../page/inbox.js"),
    include_str!("../page/share.js"),
    include_str!("../page/history.js"),
    include_str!("../page/names.js"),
    include_str!("../page/who.js"),
    include_str!("../page/whose.js"),
    include_str!("../page/start-windows.js"),
    include_str!("../page/threads.js"),
    include_str!("../page/outbox.js"),
    include_str!("../page/action.js"),
    include_str!("../page/results.js"),
    include_str!("../page/upload.js"),
    include_str!("../page/files.js"),
    include_str!("../page/kit/kit.js"),
    include_str!("../page/signs.js"),
    include_str!("../page/kit/controls.js"),
    include_str!("../page/kit/menu.js"),
    include_str!("../page/kit/tip.js"),
    include_str!("../page/kit/sections.js"),
    include_str!("../page/kit/edits.js"),
    include_str!("../page/kit/ask.js"),
    include_str!("../page/kit/steps.js"),
    include_str!("../page/kit/undo.js"),
    include_str!("../page/actions.js"),
    include_str!("../page/keys.js"),
    include_str!("../page/layout.js"),
    include_str!("../page/navigation.js"),
    include_str!("../page/topline.js"),
    include_str!("../page/warnings.js"),
    include_str!("../page/shell.js"),
    include_str!("../page/signin.js"),
    include_str!("../page/views/home.js"),
    include_str!("../page/views/work.js"),
    include_str!("../page/views/conversations.js"),
    include_str!("../page/views/messages.js"),
    include_str!("../page/views/composer.js"),
    include_str!("../page/views/pasting.js"),
    include_str!("../page/views/waiting.js"),
    include_str!("../page/views/questions.js"),
    include_str!("../page/views/approvals.js"),
    include_str!("../page/views/dialogs.js"),
    include_str!("../page/views/serving.js"),
    include_str!("../page/views/lead.js"),
    include_str!("../page/views/fleet.js"),
    include_str!("../page/views/tasks.js"),
    include_str!("../page/views/updates.js"),
    include_str!("../page/views/settings.js"),
    include_str!("../page/views/defaults.js"),
    include_str!("../page/views/joining.js"),
    include_str!("../page/views/places.js"),
    include_str!("../page/views/changes.js"),
    include_str!("../page/views/storage.js"),
    include_str!("../page/views/nets.js"),
    include_str!("../page/overlays/overlays.js"),
    include_str!("../page/overlays/confirm.js"),
    include_str!("../page/overlays/finder.js"),
    include_str!("../page/overlays/help.js"),
    include_str!("../page/overlays/pin.js"),
    include_str!("../page/overlays/rename.js"),
    include_str!("../page/start.js"),
);
const STYLE: &str = concat!(
    include_str!("../page/style/theme.css"),
    include_str!("../page/style/kit.css"),
    include_str!("../page/style/shell.css"),
    include_str!("../page/style/views.css"),
    include_str!("../page/style/whose.css"),
    include_str!("../page/style/home.css"),
    include_str!("../page/style/work.css"),
    include_str!("../page/style/cards.css"),
    include_str!("../page/style/parts.css"),
    include_str!("../page/style/touch.css"),
);
/// The window's font, made smaller by `tools/assets.py`.
const FONT: &[u8] = include_bytes!("../page/sans.woff");

/// The script without its comments and indentation, which are more than a tenth
/// of what a phone would have to load. Only the start of a line and whole lines
/// are left out, so no text of the page is touched.
static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

/// The styles, made smaller in the same way, and without spaces that mean nothing.
static SERVED_STYLE: LazyLock<String> = LazyLock::new(|| short_style(STYLE));

/// Changes with every part of the page that has to fit the others.
static VERSION: LazyLock<String> = LazyLock::new(|| {
    let mut all = blake3::Hasher::new();
    let index = include_str!("../page/index.html");
    for part in [
        index,
        &SERVED,
        &SERVED_STYLE,
        &herdr::SERVED,
        &herdr::SERVED_STYLE,
        &chat::SERVED,
        &chat::SERVED_STYLE,
        &more::SERVED,
        &sheets::SERVED,
        &inside::SERVED,
        &machines::SERVED,
        &machines::SERVED_TERMINAL,
        &disk::SERVED,
        &machines::SERVED_STYLE,
        &extra::SERVED,
        &agents::SERVED,
        &work::SERVED,
        &drive::SERVED,
        &drive::SERVED_STYLE,
        &context::SERVED,
        &context::SERVED_STYLE,
        &map::SERVED,
        &sounds::SERVED,
        &map::SERVED_STYLE,
        &flow::SERVED,
        &flow::SERVED_STYLE,
        &plane::SERVED,
        &inbox::SERVED,
        &seek::SERVED,
        &own::SERVED,
        &backup::SERVED,
        &nets::SERVED,
        &settings::SERVED,
        &viewer::SERVED,
        &viewer::SERVED_STYLE,
        &share::SERVED,
        &share::SERVED_STYLE,
        &work_limits::SERVED,
        &parts::SERVED,
        &parts::SERVED_STYLE,
        &log::SERVED,
        &log::SERVED_STYLE,
        &persons::SERVED,
        &persons::SERVED_STYLE,
        &ways::SERVED,
    ] {
        all.update(part.as_bytes());
    }
    all.finalize().to_hex()[..16].to_owned()
});

pub(crate) fn version() -> &'static str {
    &VERSION
}

/// Names its script and style with their version, so that a browser cannot mix
/// those of two versions.
static INDEX: LazyLock<String> = LazyLock::new(|| {
    let index = include_str!("../page/index.html");
    let guide = concat!(env!("CARGO_PKG_REPOSITORY"), "/tree/main/docs/guide");
    index
        .replace("{version}", version())
        .replace("{guide}", guide)
});

/// Browsers open the page from what they kept, without asking. So it opens while
/// this machine is down, which is when the phone has to find another one. There
/// is no other way without HTTPS. What it kept holds nothing of any room, and
/// an old version replaces itself (`checkVersion` in `net.js`).
const KEPT: HeaderValue = HeaderValue::from_static("private, max-age=31536000");

type Part = LazyLock<Lasting>;

macro_rules! text {
    ($text:expr) => {
        Part::new(|| Lasting::new($text.as_bytes()))
    };
}

/// Each is compressed once, when it is first asked for. Together they take so
/// long that the first page after a start would open noticeably later.
static LASTING: [(&str, Part); 50] = [
    ("/", text!(INDEX)),
    // The same page. Its script sees the address and shows the other layout.
    ("/herdr", text!(INDEX)),
    ("/herdr.js", text!(herdr::SERVED)),
    ("/herdr.css", text!(herdr::SERVED_STYLE)),
    ("/tasks.js", text!(extra::SERVED)),
    ("/flow.js", text!(flow::SERVED)),
    ("/flow.css", text!(flow::SERVED_STYLE)),
    ("/plane.js", text!(plane::SERVED)),
    ("/inbox.js", text!(inbox::SERVED)),
    ("/seek.js", text!(seek::SERVED)),
    ("/own.js", text!(own::SERVED)),
    ("/backup.js", text!(backup::SERVED)),
    ("/nets.js", text!(nets::SERVED)),
    ("/settings.js", text!(settings::SERVED)),
    ("/viewer.js", text!(viewer::SERVED)),
    ("/viewer.css", text!(viewer::SERVED_STYLE)),
    ("/share.js", text!(share::SERVED)),
    ("/share.css", text!(share::SERVED_STYLE)),
    ("/limits.js", text!(work_limits::SERVED)),
    ("/parts.js", text!(parts::SERVED)),
    ("/parts.css", text!(parts::SERVED_STYLE)),
    ("/log.js", text!(log::SERVED)),
    ("/log.css", text!(log::SERVED_STYLE)),
    ("/persons.js", text!(persons::SERVED)),
    ("/persons.css", text!(persons::SERVED_STYLE)),
    ("/ways.js", text!(ways::SERVED)),
    ("/agents.js", text!(agents::SERVED)),
    ("/work.js", text!(work::SERVED)),
    ("/drive.js", text!(drive::SERVED)),
    ("/drive.css", text!(drive::SERVED_STYLE)),
    ("/context.js", text!(context::SERVED)),
    ("/context.css", text!(context::SERVED_STYLE)),
    ("/map.js", text!(map::SERVED)),
    ("/map.css", text!(map::SERVED_STYLE)),
    ("/sounds.js", text!(sounds::SERVED)),
    ("/page.js", text!(SERVED)),
    ("/chat.js", text!(chat::SERVED)),
    ("/chat.css", text!(chat::SERVED_STYLE)),
    ("/more.js", text!(more::SERVED)),
    ("/sheets.js", text!(sheets::SERVED)),
    ("/room.js", text!(inside::SERVED)),
    ("/machines.js", text!(machines::SERVED)),
    ("/machines.css", text!(machines::SERVED_STYLE)),
    ("/terminal.js", text!(machines::SERVED_TERMINAL)),
    ("/disk.js", text!(disk::SERVED)),
    ("/page.css", text!(SERVED_STYLE)),
    ("/sans.woff", Part::new(|| Lasting::packed(FONT))),
    (
        "/icon.svg",
        Part::new(|| Lasting::new(include_bytes!("../page/icon.svg"))),
    ),
    (
        "/icon.png",
        Part::new(|| Lasting::packed(include_bytes!("../page/icon.png"))),
    ),
    (
        "/manifest.webmanifest",
        Part::new(|| Lasting::new(include_bytes!("../page/manifest.webmanifest"))),
    ),
];

/// The answer to a request for a file of the page.
pub(crate) fn answer(parts: &Parts) -> Option<Response> {
    let path = parts.uri.path();
    let mut response = find(path, &parts.headers)?;
    let of_version = |query: &str| query.strip_prefix("v=") == Some(version());
    if matches!(path, "/" | "/herdr") || parts.uri.query().is_some_and(of_version) {
        response.headers_mut().insert(CACHE_CONTROL, KEPT);
    }
    Some(response)
}

pub(crate) fn find(path: &str, asked: &HeaderMap) -> Option<Response> {
    let response = whole(path)?;
    Some(match LASTING.iter().find(|(name, _)| *name == path) {
        Some((_, lasting)) => lasting.prepare(asked, response),
        None => response,
    })
}

fn whole(path: &str) -> Option<Response> {
    let script = |text: &'static str| bytes("text/javascript; charset=utf-8", text);
    let style = |text: &'static str| bytes("text/css; charset=utf-8", text);
    Some(match path {
        "/" | "/herdr" => bytes("text/html; charset=utf-8", INDEX.as_str()),
        "/herdr.js" => script(&herdr::SERVED),
        "/herdr.css" => style(&herdr::SERVED_STYLE),
        "/chat.js" => script(&chat::SERVED),
        "/chat.css" => style(&chat::SERVED_STYLE),
        "/more.js" => script(&more::SERVED),
        "/sheets.js" => script(&sheets::SERVED),
        "/room.js" => script(&inside::SERVED),
        "/machines.js" => script(&machines::SERVED),
        "/machines.css" => style(&machines::SERVED_STYLE),
        "/terminal.js" => script(&machines::SERVED_TERMINAL),
        "/disk.js" => script(&disk::SERVED),
        "/tasks.js" => script(&extra::SERVED),
        "/flow.js" => script(&flow::SERVED),
        "/flow.css" => style(&flow::SERVED_STYLE),
        "/plane.js" => script(&plane::SERVED),
        "/inbox.js" => script(&inbox::SERVED),
        "/seek.js" => script(&seek::SERVED),
        "/own.js" => script(&own::SERVED),
        "/backup.js" => script(&backup::SERVED),
        "/nets.js" => script(&nets::SERVED),
        "/settings.js" => script(&settings::SERVED),
        "/viewer.js" => script(&viewer::SERVED),
        "/viewer.css" => style(&viewer::SERVED_STYLE),
        "/share.js" => script(&share::SERVED),
        "/share.css" => style(&share::SERVED_STYLE),
        "/limits.js" => script(&work_limits::SERVED),
        "/parts.js" => script(&parts::SERVED),
        "/parts.css" => style(&parts::SERVED_STYLE),
        "/log.js" => script(&log::SERVED),
        "/log.css" => style(&log::SERVED_STYLE),
        "/persons.js" => script(&persons::SERVED),
        "/persons.css" => style(&persons::SERVED_STYLE),
        "/ways.js" => script(&ways::SERVED),
        "/agents.js" => script(&agents::SERVED),
        "/work.js" => script(&work::SERVED),
        "/drive.js" => script(&drive::SERVED),
        "/drive.css" => style(&drive::SERVED_STYLE),
        "/context.js" => script(&context::SERVED),
        "/context.css" => style(&context::SERVED_STYLE),
        "/map.js" => script(&map::SERVED),
        "/map.css" => style(&map::SERVED_STYLE),
        "/sounds.js" => script(&sounds::SERVED),
        "/page.js" => script(&SERVED),
        "/first.js" => script(crate::early::FIRST),
        "/page.css" => style(&SERVED_STYLE),
        "/sans.woff" => cached(bytes("font/woff", FONT)),
        "/icon.svg" => bytes("image/svg+xml", include_str!("../page/icon.svg")),
        "/icon.png" => bytes("image/png", &include_bytes!("../page/icon.png")[..]),
        "/manifest.webmanifest" => bytes(
            "application/manifest+json",
            include_str!("../page/manifest.webmanifest"),
        ),
        _ => return sounds::wav(path).map(|wav| bytes("audio/wav", wav)),
    })
}

#[cfg(test)]
mod tests;
