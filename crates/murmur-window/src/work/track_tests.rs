use murmur_proto::Actor;

use super::*;

fn entry(line: usize, kind: WorkKind, name: &str, text: &str, call: Option<&str>) -> WorkEntry {
    WorkEntry {
        cursor: Cursor(format!("line-{line}")),
        block: 0,
        at: Some(line as u64),
        actor: Actor::Agent,
        kind,
        name: name.into(),
        text: text.into(),
        size: text.len() as u64,
        is_cut: false,
        failed: false,
        sensitive: false,
        call: call.map(Into::into),
        subagent: None,
    }
}

/// Uses of tools, each with its result, from this line on.
fn used(line: usize, tools: &[(&str, &str)]) -> Vec<WorkEntry> {
    let steps = tools.iter().enumerate().flat_map(|(n, (tool, input))| {
        let line = line + 2 * n;
        let call = format!("c{line}");
        [
            entry(line, WorkKind::Tool, tool, input, Some(&call)),
            entry(line + 1, WorkKind::Result, "", "fine", Some(&call)),
        ]
    });
    steps.collect()
}

fn page(entries: Vec<WorkEntry>) -> WorkPage {
    WorkPage {
        entries,
        newer: Some(Cursor("end".into())),
        ..WorkPage::default()
    }
}

fn track(entries: Vec<WorkEntry>) -> Track {
    let mut track = Track::default();
    track.absorb(page(entries), Part::Newest);
    track
}

#[test]
fn steps_that_follow_each_other_are_one_line_in_plain_words() {
    let file = |name: &str| format!("file_path: src/{name}.rs");
    let files = ["a", "b", "c", "d", "a"].map(file);
    let mut tools: Vec<_> = files.iter().map(|file| ("Read", file.as_str())).collect();
    tools.extend([("Bash", "command: cargo test"), ("Bash", "command: ls")]);
    let mut entries = used(0, &tools);
    entries.last_mut().unwrap().failed = true;
    let track = track(entries);
    let [block] = track.blocks.as_slice() else {
        panic!("{}", track.blocks.len());
    };
    let summary = words::summary(&track, &block.steps);
    assert_eq!(summary, "Read 4 files, ran 2 commands");
    let failed = block.steps.iter().filter(|step| track.has_failed(step));
    assert_eq!(failed.count(), 1);
    assert_eq!(words::title(&track, &block.steps[0]), "Read src/a.rs");
}

#[test]
fn unknown_tools_and_thoughts_are_counted_too() {
    let summary = |entries| {
        let track = track(entries);
        words::summary(&track, &track.blocks[0].steps)
    };
    let shot = ("mcp__browser__shot", "");
    assert_eq!(summary(used(0, &[shot])), "Used shot of browser");
    assert_eq!(summary(used(0, &[shot; 2])), "Used shot of browser 2 times");
    assert_eq!(summary(used(0, &[shot, ("X", "")])), "Used 2 other tools");
    let thought = |line| entry(line, WorkKind::Thinking, "", "hm", None);
    assert_eq!(summary(vec![thought(0), thought(1)]), "Thought 2 times");
    let result = entry(0, WorkKind::Result, "", "x", Some("before"));
    assert_eq!(summary(vec![result]), "1 earlier result");
}

#[test]
fn a_group_keeps_its_name_when_it_grows_at_either_end() {
    let all = used(
        0,
        &[("Read", "file_path: a"), ("Bash", "command: ls"), ("X", "")],
    );
    // It begins with a result whose tool is on the page before.
    let mut track = track(all[1..4].to_vec());
    let name = track.blocks[0].key.clone();
    track.absorb(page(all[4..].to_vec()), Part::After);
    let added = track.absorb(page(all[..1].to_vec()), Part::Before);
    assert_eq!((added.entries, added.lines), (1, 1));
    assert_eq!(track.blocks.len(), 1);
    assert_eq!(track.blocks[0].key, name);
    assert_eq!(track.blocks[0].steps.len(), 3);
    assert_eq!(track.blocks[0].steps[0].results.len(), 1);
}

#[test]
fn the_same_page_again_adds_nothing_and_a_replaced_transcript_starts_over() {
    let all = used(0, &[("X", ""), ("Y", "")]);
    let mut track = track(all.clone());
    assert_eq!(track.absorb(page(all), Part::After), Added::default());
    let changed = WorkPage {
        state: WorkState::Changed,
        ..WorkPage::default()
    };
    track.absorb(changed, Part::After);
    assert!(!track.is_loaded && track.pieces.is_empty() && track.newer.is_none());
}

#[test]
fn only_so_much_is_kept() {
    let text = |line| entry(line, WorkKind::Text, "", "x", None);
    let mut track = track((0..MAX).map(text).collect());
    track.drop_oldest();
    assert_eq!(track.pieces.len(), MAX);
    // The first two that stay are of one line, which is kept whole.
    let first = MAX + 1 - KEPT;
    track.pieces[first].entry.cursor = track.pieces[first - 1].entry.cursor.clone();
    track.absorb(page(vec![text(MAX)]), Part::After);
    track.drop_oldest();
    assert_eq!(track.pieces.len(), KEPT + 1);
    assert_eq!(track.blocks.len(), KEPT + 1);
    assert_eq!(track.older, Some(track.pieces[0].entry.cursor.clone()));
}

#[test]
fn what_could_be_a_secret_is_not_in_a_title() {
    let mut entries = used(0, &[("Bash", "command: export T=abc")]);
    entries[0].sensitive = true;
    let track = track(entries);
    assert_eq!(
        words::title(&track, &track.blocks[0].steps[0]),
        "Ran a command"
    );
}

#[test]
fn hidden_characters_are_removed_and_a_text_grows_in_parts() {
    let mut cut = entry(0, WorkKind::Text, "", "st\u{202e}art", None);
    cut.is_cut = true;
    let mut track = track(vec![cut]);
    let piece = &mut track.pieces[0];
    assert_eq!(piece.entry.text, "start");
    piece.grow("start and ", Some(10));
    assert!(piece.entry.is_cut);
    piece.grow("end", None);
    assert_eq!(piece.entry.text, "start and end");
    assert!(!piece.entry.is_cut);
}
