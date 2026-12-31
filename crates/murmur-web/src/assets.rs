//! The page, compiled into the binary.

use std::sync::LazyLock;

use hyper::{
    HeaderMap,
    header::{CACHE_CONTROL, HeaderValue},
    http::request::Parts,
};

use crate::{
    agents, chat, context, extra, flow, herdr, inside, machines, map, more, plane,
    respond::{Response, bytes, cached},
    seek,
    short::{short_style, without_comments},
    squeeze::Lasting,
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
    include_str!("../page/history.js"),
    include_str!("../page/names.js"),
    include_str!("../page/who.js"),
    include_str!("../page/threads.js"),
    include_str!("../page/outbox.js"),
    include_str!("../page/action.js"),
    include_str!("../page/results.js"),
    include_str!("../page/upload.js"),
    include_str!("../page/files.js"),
    include_str!("../page/kit/kit.js"),
    include_str!("../page/kit/controls.js"),
    include_str!("../page/kit/menu.js"),
    include_str!("../page/kit/tip.js"),
    include_str!("../page/kit/sections.js"),
    include_str!("../page/kit/edits.js"),
    include_str!("../page/kit/ask.js"),
    include_str!("../page/kit/versions.js"),
    include_str!("../page/kit/steps.js"),
    include_str!("../page/kit/undo.js"),
    include_str!("../page/actions.js"),
    include_str!("../page/keys.js"),
    include_str!("../page/layout.js"),
    include_str!("../page/navigation.js"),
    include_str!("../page/topline.js"),
    include_str!("../page/shell.js"),
    include_str!("../page/unpaired.js"),
    include_str!("../page/views/home.js"),
    include_str!("../page/views/work-entry.js"),
    include_str!("../page/views/work-talks.js"),
    include_str!("../page/views/work.js"),
    include_str!("../page/views/conversations.js"),
    include_str!("../page/views/messages.js"),
    include_str!("../page/views/composer.js"),
    include_str!("../page/views/pasting.js"),
    include_str!("../page/views/waiting.js"),
    include_str!("../page/views/questions.js"),
    include_str!("../page/views/approvals.js"),
    include_str!("../page/views/dialogs.js"),
    include_str!("../page/views/takeovers.js"),
    include_str!("../page/views/lead.js"),
    include_str!("../page/views/fleet.js"),
    include_str!("../page/views/tasks.js"),
    include_str!("../page/views/updates.js"),
    include_str!("../page/views/settings.js"),
    include_str!("../page/views/defaults.js"),
    include_str!("../page/views/joining.js"),
    include_str!("../page/views/places.js"),
    include_str!("../page/views/changes.js"),
    include_str!("../page/views/mobile.js"),
    include_str!("../page/views/storage.js"),
    include_str!("../page/views/nets.js"),
    include_str!("../page/overlays/overlays.js"),
    include_str!("../page/overlays/accept.js"),
    include_str!("../page/overlays/confirm.js"),
    include_str!("../page/overlays/finder.js"),
    include_str!("../page/overlays/help.js"),
    include_str!("../page/overlays/invite.js"),
    include_str!("../page/overlays/name.js"),
    include_str!("../page/overlays/pair.js"),
    include_str!("../page/overlays/pin.js"),
    include_str!("../page/overlays/rename.js"),
    include_str!("../page/start.js"),
);
const STYLE: &str = concat!(
    include_str!("../page/style/theme.css"),
    include_str!("../page/style/kit.css"),
    include_str!("../page/style/shell.css"),
    include_str!("../page/style/views.css"),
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
        &inside::SERVED,
        &machines::SERVED,
        &extra::SERVED,
        &agents::SERVED,
        &context::SERVED,
        &context::SERVED_STYLE,
        &map::SERVED,
        &map::SERVED_STYLE,
        &flow::SERVED,
        &flow::SERVED_STYLE,
        &plane::SERVED,
        &seek::SERVED,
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

/// Each is compressed once, when it is first asked for. Together they take so
/// long that the first page after a start would open noticeably later.
static LASTING: [(&str, Part); 25] = [
    ("/", Part::new(|| Lasting::new(INDEX.as_bytes()))),
    // The same page. Its script sees the address and shows the other layout.
    ("/herdr", Part::new(|| Lasting::new(INDEX.as_bytes()))),
    (
        "/herdr.js",
        Part::new(|| Lasting::new(herdr::SERVED.as_bytes())),
    ),
    (
        "/herdr.css",
        Part::new(|| Lasting::new(herdr::SERVED_STYLE.as_bytes())),
    ),
    (
        "/tasks.js",
        Part::new(|| Lasting::new(extra::SERVED.as_bytes())),
    ),
    (
        "/agents.js",
        Part::new(|| Lasting::new(agents::SERVED.as_bytes())),
    ),
    (
        "/context.js",
        Part::new(|| Lasting::new(context::SERVED.as_bytes())),
    ),
    (
        "/context.css",
        Part::new(|| Lasting::new(context::SERVED_STYLE.as_bytes())),
    ),
    (
        "/map.js",
        Part::new(|| Lasting::new(map::SERVED.as_bytes())),
    ),
    (
        "/map.css",
        Part::new(|| Lasting::new(map::SERVED_STYLE.as_bytes())),
    ),
    (
        "/flow.js",
        Part::new(|| Lasting::new(flow::SERVED.as_bytes())),
    ),
    (
        "/flow.css",
        Part::new(|| Lasting::new(flow::SERVED_STYLE.as_bytes())),
    ),
    (
        "/plane.js",
        Part::new(|| Lasting::new(plane::SERVED.as_bytes())),
    ),
    (
        "/seek.js",
        Part::new(|| Lasting::new(seek::SERVED.as_bytes())),
    ),
    ("/page.js", Part::new(|| Lasting::new(SERVED.as_bytes()))),
    (
        "/chat.js",
        Part::new(|| Lasting::new(chat::SERVED.as_bytes())),
    ),
    (
        "/chat.css",
        Part::new(|| Lasting::new(chat::SERVED_STYLE.as_bytes())),
    ),
    (
        "/more.js",
        Part::new(|| Lasting::new(more::SERVED.as_bytes())),
    ),
    (
        "/room.js",
        Part::new(|| Lasting::new(inside::SERVED.as_bytes())),
    ),
    (
        "/machines.js",
        Part::new(|| Lasting::new(machines::SERVED.as_bytes())),
    ),
    (
        "/page.css",
        Part::new(|| Lasting::new(SERVED_STYLE.as_bytes())),
    ),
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
    Some(match path {
        "/" | "/herdr" => bytes("text/html; charset=utf-8", INDEX.as_str()),
        "/herdr.js" => bytes("text/javascript; charset=utf-8", herdr::SERVED.as_str()),
        "/herdr.css" => bytes("text/css; charset=utf-8", herdr::SERVED_STYLE.as_str()),
        "/chat.js" => bytes("text/javascript; charset=utf-8", chat::SERVED.as_str()),
        "/chat.css" => bytes("text/css; charset=utf-8", chat::SERVED_STYLE.as_str()),
        "/more.js" => bytes("text/javascript; charset=utf-8", more::SERVED.as_str()),
        "/room.js" => bytes("text/javascript; charset=utf-8", inside::SERVED.as_str()),
        "/machines.js" => bytes("text/javascript; charset=utf-8", machines::SERVED.as_str()),
        "/tasks.js" => bytes("text/javascript; charset=utf-8", extra::SERVED.as_str()),
        "/context.js" => bytes("text/javascript; charset=utf-8", context::SERVED.as_str()),
        "/context.css" => bytes("text/css; charset=utf-8", context::SERVED_STYLE.as_str()),
        "/agents.js" => bytes("text/javascript; charset=utf-8", agents::SERVED.as_str()),
        "/map.js" => bytes("text/javascript; charset=utf-8", map::SERVED.as_str()),
        "/map.css" => bytes("text/css; charset=utf-8", map::SERVED_STYLE.as_str()),
        "/flow.js" => bytes("text/javascript; charset=utf-8", flow::SERVED.as_str()),
        "/flow.css" => bytes("text/css; charset=utf-8", flow::SERVED_STYLE.as_str()),
        "/plane.js" => bytes("text/javascript; charset=utf-8", plane::SERVED.as_str()),
        "/seek.js" => bytes("text/javascript; charset=utf-8", seek::SERVED.as_str()),
        "/page.js" => bytes("text/javascript; charset=utf-8", SERVED.as_str()),
        "/page.css" => bytes("text/css; charset=utf-8", SERVED_STYLE.as_str()),
        "/sans.woff" => cached(bytes("font/woff", FONT)),
        "/icon.svg" => bytes("image/svg+xml", include_str!("../page/icon.svg")),
        "/icon.png" => bytes("image/png", &include_bytes!("../page/icon.png")[..]),
        "/manifest.webmanifest" => bytes(
            "application/manifest+json",
            include_str!("../page/manifest.webmanifest"),
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::squeeze::gzip;
    use flate2::Compression;
    use std::path::{Path, PathBuf};

    #[test]
    fn no_text_of_the_styles_has_signs_that_are_made_shorter() {
        assert!(!STYLE.contains("content: ';") && !STYLE.contains("content: '{"));
    }

    #[test]
    fn the_whole_page_stays_small() {
        let page = include_str!("../page/index.html").len() + SERVED.len() + SERVED_STYLE.len();
        let icons = include_str!("../page/icon.svg").len()
            + include_bytes!("../page/icon.png").len()
            + include_str!("../page/manifest.webmanifest").len();
        assert!(page + icons < 430_000, "{} bytes", page + icons);
        let parts = [include_str!("../page/index.html"), &SERVED, &SERVED_STYLE];
        let small = |part: &str| gzip(part.as_bytes(), Compression::best()).unwrap().len();
        let sent: usize = parts.into_iter().map(small).sum();
        assert!(sent + icons < 128_000, "{} bytes sent", sent + icons);
        // Browsers keep it, so it is loaded once.
        assert!(FONT.len() < 200_000, "{} bytes", FONT.len());
    }

    #[test]
    fn only_comments_are_left_out() {
        let script = "// Why.\nconst a = 'b'; // c\n  // More.\n// MIT License\n  go(a);\n";
        let kept = "const a = 'b'; // c\n// MIT License\ngo(a);\n";
        assert_eq!(without_comments(script), kept);
        // A text over several lines could have one that only looks like a comment.
        let mut is_text = false;
        for line in SCRIPT.lines() {
            assert!(!is_text || !line.trim_start().starts_with("//"), "{line}");
            let is_comment = !is_text && line.trim_start().starts_with("//");
            is_text ^= !is_comment && line.matches('`').count() % 2 == 1;
        }
        assert!(!is_text);
    }

    fn files(folder: &Path) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(folder).unwrap();
        entries
            .map(|entry| entry.unwrap().path())
            .flat_map(|path| match path.is_dir() {
                true => files(&path),
                false => vec![path],
            })
            .collect()
    }

    #[test]
    fn page_files_follow_the_line_limit_and_never_write_markup() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("page");
        for path in files(&folder) {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            assert!(text.lines().count() <= 400, "{}", path.display());
            for banned in ["innerHTML", "outerHTML", "insertAdjacentHTML", "eval("] {
                assert!(!text.contains(banned), "{}: {banned}", path.display());
            }
        }
    }

    #[test]
    fn a_file_is_only_prepared_when_it_is_asked_for() {
        // Other tests of this process ask for no file of the page.
        let ready = |path: &str| {
            let part = LASTING.iter().find(|(name, _)| *name == path).unwrap();
            LazyLock::get(&part.1).is_some()
        };
        find("/", &HeaderMap::new()).unwrap();
        assert!(ready("/"));
        assert!(!ready("/page.js") && !ready("/herdr.js") && !ready("/sans.woff"));
    }

    #[test]
    fn every_page_file_is_served() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("page");
        // These have lists of their own, or none yet.
        let apart = ["agents", "app", "chat", "context", "herdr", "more", "room"]
            .map(|name| folder.join(name));
        let is_page = |path: &PathBuf| !apart.iter().any(|one| path.starts_with(one));
        let late = [
            extra::SCRIPT,
            machines::SCRIPT,
            agents::SCRIPT,
            map::SCRIPT,
            flow::SCRIPT,
            plane::SCRIPT,
            seek::SCRIPT,
        ];
        for path in files(&folder).into_iter().filter(is_page) {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let is_served = match path.extension().and_then(|kind| kind.to_str()) {
                Some("js") => late.iter().chain([&SCRIPT]).any(|all| all.contains(&text)),
                Some("css") => {
                    STYLE.contains(&text) || [map::STYLE, flow::STYLE].contains(&text.as_str())
                }
                _ => continue,
            };
            assert!(is_served, "{}", path.display());
        }
    }
}
