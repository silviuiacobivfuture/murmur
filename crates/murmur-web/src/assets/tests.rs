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
    let page = include_str!("../../page/index.html").len() + SERVED.len() + SERVED_STYLE.len();
    let icons = include_str!("../../page/icon.svg").len()
        + include_bytes!("../../page/icon.png").len()
        + include_str!("../../page/manifest.webmanifest").len();
    assert!(page + icons < 430_000, "{} bytes", page + icons);
    let parts = [
        include_str!("../../page/index.html"),
        &SERVED,
        &SERVED_STYLE,
    ];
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
    let apart = [
        "agents", "app", "chat", "context", "drive", "herdr", "more", "room", "sheets", "sounds",
        "viewer",
    ]
    .map(|name| folder.join(name));
    let is_page = |path: &PathBuf| !apart.iter().any(|one| path.starts_with(one));
    let late = [
        extra::SCRIPT,
        machines::SCRIPT,
        machines::TERMINAL,
        disk::SCRIPT,
        agents::SCRIPT,
        work::SCRIPT,
        map::SCRIPT,
        flow::SCRIPT,
        inbox::SCRIPT,
        plane::SCRIPT,
        seek::SCRIPT,
        share::SCRIPT,
        own::SCRIPT,
        backup::SCRIPT,
        settings::SCRIPT,
        log::SCRIPT,
        ways::SCRIPT,
        crate::nets::SCRIPT,
        crate::persons::SCRIPT,
        crate::work_limits::SCRIPT,
        crate::parts::SCRIPT,
        crate::early::FIRST,
    ];
    for path in files(&folder).into_iter().filter(is_page) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let is_served = match path.extension().and_then(|kind| kind.to_str()) {
            Some("js") => late.iter().chain([&SCRIPT]).any(|all| all.contains(&text)),
            Some("css") => {
                let own = [
                    machines::STYLE,
                    map::STYLE,
                    flow::STYLE,
                    share::STYLE,
                    log::STYLE,
                    crate::persons::STYLE,
                    crate::parts::STYLE,
                ];
                STYLE.contains(&text) || own.contains(&text.as_str())
            }
            _ => continue,
        };
        assert!(is_served, "{}", path.display());
    }
}
