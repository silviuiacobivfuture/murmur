//! The page, compiled into the binary.

use crate::respond::{Response, bytes};

/// One script, so that the page needs few round trips. The order matters only
/// for `start.js`, which runs the page.
const SCRIPT: &str = concat!(
    include_str!("../page/dom.js"),
    include_str!("../page/words.js"),
    include_str!("../page/net.js"),
    include_str!("../page/pending.js"),
    include_str!("../page/flock.js"),
    include_str!("../page/now.js"),
    include_str!("../page/log.js"),
    include_str!("../page/sheet.js"),
    include_str!("../page/pair.js"),
    include_str!("../page/start.js"),
);
const STYLE: &str = concat!(
    include_str!("../page/base.css"),
    include_str!("../page/parts.css")
);

pub(crate) fn find(path: &str) -> Option<Response> {
    Some(match path {
        "/" => bytes(
            "text/html; charset=utf-8",
            include_str!("../page/index.html"),
        ),
        "/page.js" => bytes("text/javascript; charset=utf-8", SCRIPT),
        "/page.css" => bytes("text/css; charset=utf-8", STYLE),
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

    #[test]
    fn the_whole_page_stays_small() {
        let page = include_str!("../page/index.html").len() + SCRIPT.len() + STYLE.len();
        let icons = include_str!("../page/icon.svg").len()
            + include_bytes!("../page/icon.png").len()
            + include_str!("../page/manifest.webmanifest").len();
        assert!(page + icons < 100_000, "{} bytes", page + icons);
    }

    #[test]
    fn page_files_follow_the_line_limit_and_never_write_markup() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/page");
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            assert!(text.lines().count() <= 400, "{}", path.display());
            for banned in ["innerHTML", "outerHTML", "insertAdjacentHTML", "eval("] {
                assert!(!text.contains(banned), "{}: {banned}", path.display());
            }
        }
    }
}
