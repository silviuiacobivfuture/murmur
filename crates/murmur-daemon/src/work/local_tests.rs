use std::{
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

use murmur_proto::BlockAsk;
use serde_json::{Value, json};

use super::*;
use crate::work::open::open;

const ID: &str = "0a-1";

struct Stage {
    _folder: tempfile::TempDir,
    path: PathBuf,
}

impl Stage {
    fn new(content: &[u8]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let project = folder.path().join("projects/app");
        fs::create_dir_all(&project).unwrap();
        let path = project.join(format!("{ID}.jsonl"));
        fs::write(&path, content).unwrap();
        Self {
            _folder: folder,
            path,
        }
    }

    fn append(&self, content: &[u8]) {
        let mut file = OpenOptions::new().append(true).open(&self.path).unwrap();
        file.write_all(content).unwrap();
    }

    fn page(&self, at: &At) -> Reading {
        let page = page(open(&self.path, ID, None).unwrap(), at);
        let json = serde_json::to_vec(&page.page).unwrap();
        assert!(json.len() <= WORK_BYTES, "{} bytes", json.len());
        assert!(page.page.entries.len() <= WORK_ENTRIES);
        page
    }

    fn block(&self, entry: &WorkEntry, offset: u64) -> BlockText {
        let ask = BlockAsk {
            agent: "api@desk".parse().unwrap(),
            subagent: None,
            cursor: entry.cursor.clone(),
            block: entry.block,
            offset,
        };
        let text = block(open(&self.path, ID, None).unwrap(), &ask);
        assert!(serde_json::to_vec(&text).unwrap().len() <= BLOCK_BYTES);
        text
    }

    /// Everything, from the newest page back.
    fn all(&self) -> Vec<WorkEntry> {
        let mut page = self.page(&At::Newest).page;
        let mut all = page.entries;
        while let Some(older) = page.older {
            page = self.page(&At::Before(older)).page;
            assert_eq!(page.state, WorkState::Ok);
            all.splice(0..0, page.entries);
        }
        all
    }
}

fn line(value: &Value) -> Vec<u8> {
    let mut line = value.to_string().into_bytes();
    line.push(b'\n');
    line
}

fn said(text: &str) -> Vec<u8> {
    line(&json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}}))
}

fn numbered(range: std::ops::Range<usize>) -> Vec<u8> {
    range.flat_map(|n| said(&n.to_string())).collect()
}

fn texts(entries: &[WorkEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.text.as_str()).collect()
}

fn numbers(range: std::ops::Range<usize>) -> Vec<String> {
    range.map(|n| n.to_string()).collect()
}

#[test]
fn pages_join_without_gaps() {
    let stage = Stage::new(&numbered(0..250));
    let newest = stage.page(&At::Newest).page;
    assert_eq!(texts(&newest.entries), numbers(150..250));
    assert_eq!(texts(&stage.all()), numbers(0..250));

    // An entry is a place as well.
    let before = At::Before(newest.entries[5].cursor.clone());
    assert_eq!(texts(&stage.page(&before).page.entries), numbers(55..155));

    let mut at = At::After(newest.newer.unwrap());
    assert_eq!(stage.page(&at).page.entries, []);
    stage.append(&numbered(250..400));
    for expected in [250..350, 350..400, 400..400] {
        let page = stage.page(&at).page;
        assert_eq!(texts(&page.entries), numbers(expected));
        at = At::After(page.newer.unwrap());
    }
}

#[test]
fn an_empty_transcript_is_an_empty_page() {
    let page = Stage::new(b"").page(&At::Newest).page;
    assert_eq!((page.state, page.older), (WorkState::Ok, None));
}

#[test]
fn a_line_that_is_still_being_written_waits() {
    let stage = Stage::new(&numbered(0..2));
    let next = said("later");
    let (start, rest) = next.split_at(20);
    stage.append(start);
    let page = stage.page(&At::Newest).page;
    assert_eq!((texts(&page.entries), page.skipped), (vec!["0", "1"], 0));
    let at = At::After(page.newer.unwrap());
    let page = stage.page(&at).page;
    assert_eq!((page.entries.len(), page.skipped), (0, 0));
    stage.append(rest);
    let at = At::After(page.newer.unwrap());
    assert_eq!(texts(&stage.page(&at).page.entries), ["later"]);
}

#[test]
fn a_replaced_file_is_noticed() {
    let stage = Stage::new(&numbered(0..5));
    let page = stage.page(&At::Newest).page;
    let cursor = page.entries[3].cursor.clone();
    let is_changed = |cursor: &Cursor| {
        let ats = [At::After(cursor.clone()), At::Before(cursor.clone())];
        let pages = ats.map(|at| stage.page(&at).page);
        let entry = WorkEntry {
            cursor: cursor.clone(),
            ..page.entries[0].clone()
        };
        let is_changed = pages.iter().all(|page| page.state == WorkState::Changed);
        assert_eq!(
            is_changed,
            stage.block(&entry, 0).state == WorkState::Changed
        );
        is_changed
    };
    assert!(!is_changed(&cursor));
    let (mark, at) = cursor.0.split_once('-').unwrap();
    let at: u64 = at.parse().unwrap();
    for wrong in [
        String::new(),
        "x".into(),
        mark.into(),
        format!("{mark}-"),
        format!("{mark}--1"),
        format!("{mark}-{}", at + 1),
        format!("{mark}-{}", u64::MAX),
        format!("{mark}-{at}-{}", u64::MAX),
        format!("{mark}-{at}-0-0"),
        format!("0000000000000000-{at}"),
        "é".repeat(8) + "-0",
    ] {
        assert!(is_changed(&Cursor(wrong.clone())), "{wrong}");
    }
    // Shorter, in the same file.
    let file = OpenOptions::new().write(true).open(&stage.path).unwrap();
    file.set_len(at - 1).unwrap();
    assert!(is_changed(&cursor));
    // Other content of the same length, also in the same file.
    fs::write(&stage.path, numbered(5..10)).unwrap();
    assert!(is_changed(&cursor));
    // Another file with the same content.
    let content = numbered(0..5);
    let other = stage.path.with_extension("new");
    fs::write(&other, content).unwrap();
    fs::rename(&other, &stage.path).unwrap();
    assert!(is_changed(&cursor));
}

/// It is open already, so what was replaced is read to its end.
#[test]
fn replacing_a_file_while_it_is_read_mixes_nothing() {
    let stage = Stage::new(&numbered(0..5));
    let found = open(&stage.path, ID, None).unwrap();
    let other = stage.path.with_extension("new");
    fs::write(&other, numbered(5..10)).unwrap();
    fs::rename(&other, &stage.path).unwrap();
    assert_eq!(texts(&page(found, &At::Newest).page.entries), numbers(0..5));

    let found = open(&stage.path, ID, None).unwrap();
    let mut transcript = Transcript::new(found.file).unwrap();
    fs::write(&stage.path, "").unwrap();
    let error = backwards(&mut transcript, None, false).unwrap_err();
    assert_eq!(after(&error), WorkState::Changed);
}

#[test]
fn a_huge_line_is_named_and_the_rest_is_there() {
    let huge = said(&"x".repeat(5 * 1024 * 1024));
    let content = [numbered(0..3), huge.clone(), numbered(3..6)].concat();
    let stage = Stage::new(&content);
    let all = stage.all();
    assert_eq!(all.len(), 7);
    assert_eq!((all[2].text.as_str(), all[4].text.as_str()), ("2", "3"));
    let notice = &all[3];
    assert_eq!(notice.kind, WorkKind::Notice);
    assert_eq!(notice.size, huge.len() as u64);
    assert_eq!(stage.block(notice, 0), BlockText::default());
}

#[test]
fn a_long_text_comes_in_parts() {
    let text = "é\"\n\u{1}".repeat(100_000);
    let stage = Stage::new(&said(&text));
    let entry = stage.page(&At::Newest).page.entries.remove(0);
    assert!(entry.is_cut && text.starts_with(&entry.text));
    assert!(entry.text.len() <= WORK_TEXT);
    assert_eq!(entry.size, text.len() as u64);
    let mut whole = entry.text.clone();
    let mut parts = 0;
    let mut next = Some(whole.len() as u64);
    while let Some(offset) = next {
        let part = stage.block(&entry, offset);
        whole += &part.text;
        next = part.next;
        parts += 1;
    }
    assert!(whole == text && parts > 1);
    assert_eq!(stage.block(&entry, u64::MAX), BlockText::default());
    let gone = WorkEntry { block: 7, ..entry };
    assert_eq!(stage.block(&gone, 0).state, WorkState::Changed);
}

/// Every line can hold more than a page may.
#[test]
fn pages_stay_within_their_size() {
    let bad = "\u{1}".repeat(3000);
    let blocks = vec![json!({"type": "text", "text": bad}); 150];
    let full = line(&json!({"type": "assistant", "message": {"content": blocks}}));
    let stage = Stage::new(&[numbered(0..1), full, numbered(1..2)].concat());
    let page = stage.page(&At::Newest).page;
    assert_eq!(texts(&page.entries), ["1"]);
    let page = stage.page(&At::Before(page.older.unwrap())).page;
    assert_eq!((page.entries.len(), page.skipped), (WORK_ENTRIES, 50));
    assert!(page.entries.iter().all(|entry| entry.is_cut));
    assert_eq!(stage.all().len(), 102);
}

#[test]
fn secrets_are_marked_even_if_they_are_cut_off() {
    let text = format!("{} PASSWORD=correcthorse", "x ".repeat(4000));
    let stage = Stage::new(&[said(&text), said("nothing")].concat());
    let entries = stage.page(&At::Newest).page.entries;
    assert!(entries[0].sensitive && !entries[0].text.contains("PASSWORD"));
    assert!(!entries[1].sensitive);
}

#[test]
fn the_use_of_a_tool_knows_its_subagent() {
    let used = |id: &str| {
        line(&json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": id, "name": "Agent", "input": {}}]}}))
    };
    let stage = Stage::new(&[used("t1"), used("t2")].concat());
    let folder = stage.path.with_extension("").join("subagents");
    fs::create_dir_all(&folder).unwrap();
    let note = |id: &str, call: &str| {
        let note = json!({"toolUseId": call, "agentType": "Explore"}).to_string();
        fs::write(folder.join(format!("agent-{id}.meta.json")), note).unwrap();
    };
    note("a1", "t1");
    note("B1", "t2");
    fs::write(folder.join("agent-c1.meta.json"), "{").unwrap();
    let entries = stage.page(&At::Newest).page.entries;
    let subagents = entries.iter().map(|entry| entry.subagent.as_deref());
    assert_eq!(subagents.collect::<Vec<_>>(), [Some("a1"), None]);
}

/// 100 MB of what fills most real ones: records that are not shown.
#[test]
fn a_huge_file_is_read_in_small_steps() {
    let blob = json!({"type": "api-request-blob", "x": "y".repeat(1024 * 1024)});
    let blobs = line(&blob).repeat(20);
    let mut content = Vec::new();
    for n in 0..5 {
        content.extend(numbered(n..n + 1));
        content.extend(&blobs);
    }
    assert!(content.len() > 100_000_000);
    let stage = Stage::new(&content);
    let started = Instant::now();
    let page = stage.page(&At::Newest);
    assert!(page.is_paused && page.page.older.is_some());
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(texts(&stage.all()), numbers(0..5));
}

#[test]
fn random_files_never_crash() {
    let mut state = 7_u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for _ in 0..300 {
        let mut content = numbered(0..random(300) + 1);
        for _ in 0..random(40) {
            let at = random(content.len());
            content[at] = b"\n\"{}\xff\0"[random(6)];
        }
        content.truncate(random(content.len()) + 1);
        let stage = Stage::new(&content);
        let backwards = stage.all();
        let page = stage.page(&At::Newest).page;
        // From the start, the same entries appear.
        let start = Cursor(format!(
            "{}-0",
            page.newer.unwrap().0.split_once('-').unwrap().0
        ));
        let mut at = At::After(start);
        let mut forwards = Vec::new();
        loop {
            let page = stage.page(&at).page;
            if page.entries.is_empty() {
                break;
            }
            forwards.extend(page.entries);
            at = At::After(page.newer.unwrap());
        }
        assert_eq!(forwards, backwards);
    }
}
