//! What murmur keeps or installs on a machine, and what brings each to a new version. A new
//! file fails these tests until somebody decided that here.

use std::{fs, path::Path};

use murmur_proto::UpdateStep;

enum How {
    Step(UpdateStep),
    /// No step is needed, for this reason.
    Reads(&'static str),
}
use How::{Reads, Step};

/// Written again at each start, or only for a moment.
const PASSING: How = Reads("it says what is now, and each version writes it again");
/// An entry or a field that it does not know gets its usual value.
const TOLERANT: How = Reads("it is JSON, and a field that is missing gets its usual value");

/// By the name in the code, in the data folder of murmur.
const FILES: [(&str, How); 48] = [
    ("machine.key", Reads("the form of a key never changes")),
    ("session.json", TOLERANT),
    ("leaving.json", TOLERANT),
    (
        "murmur.db",
        Reads("the store changes its tables when it opens, and keeps old entries as they are"),
    ),
    ("files", Reads("these are files of the Human")),
    ("defaults.json", TOLERANT),
    ("around.json", TOLERANT),
    ("router.json", TOLERANT),
    ("contexts.json", TOLERANT),
    ("limits.json", TOLERANT),
    ("start_context.md", Reads("this is a text of the Human")),
    ("warnings.json", TOLERANT),
    ("starts.json", TOLERANT),
    ("backup.json", TOLERANT),
    ("trial.json", TOLERANT),
    ("later.json", TOLERANT),
    ("offered.json", TOLERANT),
    ("record.json", TOLERANT),
    ("starts_told.json", PASSING),
    (
        "moving-on.json",
        Reads("the steps of an update write it themselves"),
    ),
    ("moving-on.lock", PASSING),
    ("moving-on-told.json", PASSING),
    ("phones.json", TOLERANT),
    ("page.json", TOLERANT),
    ("page_off.json", TOLERANT),
    ("downloads", Reads("these are files of the Human")),
    ("news.json", TOLERANT),
    ("sounds.json", TOLERANT),
    ("start.json", TOLERANT),
    ("router_mcp.json", PASSING),
    ("past.json", TOLERANT),
    ("paste.json", TOLERANT),
    // Of the program.
    ("plugin", Step(UpdateStep::Plugin)),
    ("window.json", TOLERANT),
    ("settings.json", Step(UpdateStep::Keys)),
    ("moonlight-told", PASSING),
    ("passing.lock", PASSING),
    ("hotkeys.json", PASSING),
    ("hotkeys-test", PASSING),
    ("hotkeys-update.json", Step(UpdateStep::Keys)),
    ("notices", PASSING),
    ("windows", PASSING),
    // Outside of that folder.
    ("murmur.service", Step(UpdateStep::Service)),
    ("murmur.daemon.plist", Step(UpdateStep::Service)),
    ("murmur.conf", Step(UpdateStep::Keys)),
    ("desktop.lock", Step(UpdateStep::DesktopPart)),
    (
        "config of i3",
        Reads("only the line for the keys is in it, which is the same in all versions"),
    ),
    (
        "authorized_keys",
        Reads(
            "murmur writes no line into it; one that `murmur ssh` needed ends with its Claude session",
        ),
    ),
];

fn sources(folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|it| it == "rs") {
            found.push(fs::read_to_string(path).unwrap());
        }
    }
}

/// The text between the first two quotes.
fn quoted(line: &str) -> Option<&str> {
    line.split('"').nth(1)
}

#[test]
fn each_stored_file_has_a_step_or_a_reason() {
    let profile = include_str!("../../../murmur-daemon/src/profile.rs");
    let own = profile
        .lines()
        .filter(|line| line.contains("const ") && line.contains(": &str ="));
    let mut names: Vec<_> = own.filter_map(quoted).map(str::to_owned).collect();
    assert!(names.len() > 20, "{names:?}");

    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = Vec::new();
    sources(&here.join("../murmur-daemon/src"), &mut all);
    for line in all.iter().flat_map(|text| text.lines()) {
        let is_file = line.ends_with(".json\";") || line.ends_with(".lock\";");
        if is_file && line.contains("const ") {
            names.extend(quoted(line).map(str::to_owned));
        }
    }
    all.clear();
    sources(&here.join("src"), &mut all);
    for text in &all {
        let parts = text.split("data_folder().join(\"").skip(1);
        names.extend(
            parts
                .filter_map(|rest| rest.split('"').next())
                .map(str::to_owned),
        );
    }
    for name in names {
        let is_known = FILES.iter().any(|(known, _)| *known == name);
        assert!(
            is_known,
            "{name}: what does an update do with it? See moving_on/stored.rs"
        );
    }
}

#[test]
fn each_step_is_for_something_or_has_a_reason() {
    for (name, how) in &FILES {
        if let Reads(why) = how {
            assert!(why.split(' ').count() > 4, "{name}");
        }
    }
    for step in UpdateStep::ALL {
        let is_used = FILES
            .iter()
            .any(|(_, how)| matches!(how, Step(it) if *it == step));
        // These are about programs that run, a yes of the system, and the room.
        let is_other = matches!(
            step,
            UpdateStep::PressKeys | UpdateStep::Claudes | UpdateStep::Window | UpdateStep::Lead
        );
        assert!(is_used != is_other, "{step:?}");
    }
}
