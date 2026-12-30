//! What the agent `api-review` did, invented, and served as the real daemon
//! serves a transcript.

use std::collections::BTreeMap;

use murmur_core::Address;
use murmur_proto::{
    Actor, At, BlockAsk, BlockText, Cursor, Event, Failure, Item, Reply, WORK_TEXT, WorkAsk,
    WorkEntry, WorkKind, WorkPage, WorkState,
};

use super::data::{self, MINUTE, now};

/// Small, so that there are earlier pages.
const PAGE: usize = 40;

/// Transcripts by the ID of the subagent, where the agent's own has none.
#[derive(Default)]
pub struct Work {
    pub transcripts: BTreeMap<Option<String>, Vec<Line>>,
    /// Answers everything with this.
    pub refuse: Option<Failure>,
}

/// An entry with its whole text.
pub type Line = WorkEntry;

fn entry(actor: Actor, kind: WorkKind, name: &str, text: &str) -> Line {
    WorkEntry {
        cursor: Cursor(String::new()),
        block: 0,
        at: None,
        actor,
        kind,
        name: name.into(),
        text: text.into(),
        size: text.len() as u64,
        is_cut: false,
        failed: false,
        sensitive: false,
        call: None,
        subagent: None,
    }
}

pub fn said(actor: Actor, name: &str, text: &str) -> Line {
    entry(actor, WorkKind::Text, name, text)
}

/// The use of a tool and its result.
pub fn used(call: &str, tool: &str, input: &str, result: &str) -> [Line; 2] {
    let mut use_ = entry(Actor::Agent, WorkKind::Tool, tool, input);
    let mut back = entry(Actor::Agent, WorkKind::Result, "", result);
    use_.call = Some(call.into());
    back.call = Some(call.into());
    [use_, back]
}

fn failed(mut pair: [Line; 2]) -> [Line; 2] {
    pair[1].failed = true;
    pair
}

fn started(mut pair: [Line; 2], subagent: Option<&str>) -> [Line; 2] {
    pair[0].subagent = subagent.map(Into::into);
    pair
}

/// Gives the lines their places and times, the last one now.
fn placed(mut lines: Vec<Line>) -> Vec<Line> {
    let count = lines.len() as u64;
    for (line, n) in lines.iter_mut().zip(0..) {
        line.cursor = Cursor(format!("line-{n}"));
        line.at = Some(now() - (count - n) * MINUTE / 2);
    }
    lines
}

/// Adds to the end, as if the agent went on.
pub fn more(work: &mut Work, lines: Vec<Line>) {
    let known = work.transcripts.entry(None).or_default();
    for mut line in lines {
        line.cursor = Cursor(format!("line-{}", known.len()));
        line.at = Some(now());
        known.push(line);
    }
}

pub fn sample() -> Work {
    use Actor::{Agent, Human, System, Teammate};
    let mut own = Vec::new();
    for n in 0..60 {
        own.push(said(Human, "", &format!("Earlier task {n}")));
        own.extend(used(
            &format!("old{n}"),
            "Read",
            &format!("file_path: src/old_{n}.rs"),
            "fn main() {}",
        ));
        own.push(said(Agent, "", &format!("Task {n} is done.")));
    }
    own.push(said(
        Human,
        "",
        "Check that every handler in routes.rs returns the documented error codes.",
    ));
    own.push(entry(
        Agent,
        WorkKind::Thinking,
        "",
        "The table in docs/errors.md is probably the newest. I compare both ways.",
    ));
    own.push(said(
        Agent,
        "",
        "I will read the handlers first, then compare them with the table in docs/errors.md.",
    ));
    for (n, file) in ["routes.rs", "error.rs", "api.rs", "owner.rs"]
        .iter()
        .enumerate()
    {
        let input = format!("file_path: /home/ann/code/api/src/{file}");
        own.extend(used(
            &format!("read{n}"),
            "Read",
            &input,
            "1  use hyper::Request;\n2  \n3  <script>alert(1)</script>",
        ));
    }
    let long =
        "test routes::tests::codes_are_documented ... ok\n".repeat(900) + "test result: ok\n";
    own.extend(used(
        "bash1",
        "Bash",
        "command: cargo test --workspace\ndescription: Run all tests",
        &long,
    ));
    own.extend(failed(used(
        "bash2",
        "Bash",
        "command: cargo clippy -- -D warnings",
        "error: this `if` has identical blocks\n  --> src/routes.rs:118:9\n\nerror: could not compile `api`",
    )));
    own.push(said(
        Teammate,
        "docs@laptop",
        "Please also add the new code `page.offline` to the table. <img src=x onerror=alert(1)>",
    ));
    let mut secret = used(
        "bash3",
        "Bash",
        "command: export API_TOKEN=example-not-real",
        "API_TOKEN=example-not-real",
    );
    secret[0].sensitive = true;
    secret[1].sensitive = true;
    own.extend(secret);
    own.push(said(
        Agent,
        "",
        "Two handlers return codes that nobody documented. I let two subagents look further.",
    ));
    own.extend(started(used(
        "task1",
        "Agent",
        "description: Find undocumented codes\nprompt: Look for codes that are not in docs/errors.md.\nsubagent_type: Explore",
        "Found 3 codes: page.off, page.offline, web.slow",
    ), Some("a1f")));
    own.extend(started(used(
        "task2",
        "Agent",
        "description: Look at old versions\nprompt: Look at the last release.\nsubagent_type: Plan",
        "The last release had the same codes.",
    ), None));
    let mut picture = entry(Agent, WorkKind::Result, "image/png", "");
    picture.size = 184_000;
    picture.call = Some("shot".into());
    own.extend(used(
        "shot",
        "mcp__browser__screenshot",
        "url: http://127.0.0.1:8080/",
        "",
    ));
    own.push(picture);
    own.extend(used(
        "search",
        "Grep",
        "pattern: ErrorCode::[A-Z]\\w+",
        "42 matches",
    ));
    own.extend(used(
        "edit",
        "Edit",
        "file_path: docs/errors.md\nold_string: a\nnew_string: b",
        "Updated",
    ));
    let mut error = entry(
        System,
        WorkKind::Notice,
        "",
        "API Error: 529 overloaded. Trying again in 5 seconds",
    );
    error.failed = true;
    own.push(error);
    own.push(entry(
        System,
        WorkKind::Notice,
        "",
        "Conversation compacted",
    ));
    own.push(said(
        Agent,
        "",
        "The table now has all 31 codes. The two handlers return the documented ones.",
    ));
    let [running, _] = used("last", "Bash", "command: cargo test -p api", "");
    own.push(running);

    let mut explore = vec![said(
        Agent,
        "",
        "Look for codes that are not in docs/errors.md.",
    )];
    explore.extend(used(
        "s1",
        "Grep",
        "pattern: code: \"",
        "src/error.rs: 14 matches",
    ));
    explore.extend(failed(used(
        "s2",
        "Read",
        "file_path: docs/error.md",
        "File does not exist.",
    )));
    explore.extend(started(used(
        "s3",
        "Agent",
        "description: Check the window too\nprompt: The same for the window.\nsubagent_type: Explore",
        "The window has none.",
    ), Some("b2e")));
    explore.push(said(
        Agent,
        "",
        "Found 3 codes: page.off, page.offline, web.slow",
    ));
    let mut inner = vec![said(Agent, "", "The same for the window.")];
    inner.extend(used(
        "t1",
        "Bash",
        "command: grep -rn code crates/window",
        "",
    ));
    inner.push(said(Agent, "", "The window has none."));
    Work {
        transcripts: [
            (None, placed(own)),
            (Some("a1f".into()), placed(explore)),
            (Some("b2e".into()), placed(inner)),
        ]
        .into(),
        refuse: None,
    }
}

pub fn refusal(code: &str, message: &str) -> Failure {
    Failure {
        code: code.into(),
        message: message.into(),
        why: "an example".into(),
        fix: "try it".into(),
    }
}

fn place(cursor: &Cursor) -> usize {
    cursor.0.strip_prefix("line-").unwrap().parse().unwrap()
}

pub fn page(work: &Work, ask: &WorkAsk) -> Reply {
    if let Some(failure) = &work.refuse {
        return Reply::Failed(failure.clone());
    }
    let Some(lines) = work.transcripts.get(&ask.subagent) else {
        return Reply::Work(WorkPage {
            state: WorkState::Missing,
            ..WorkPage::default()
        });
    };
    let (start, end) = match &ask.at {
        At::Newest => (lines.len().saturating_sub(PAGE), lines.len()),
        At::Before(cursor) => (place(cursor).saturating_sub(PAGE), place(cursor)),
        At::After(cursor) => (place(cursor), lines.len()),
    };
    let entries = lines[start..end].iter().cloned().map(|mut line| {
        line.is_cut = line.text.len() > WORK_TEXT;
        line.text.truncate(line.text.floor_char_boundary(WORK_TEXT));
        line
    });
    Reply::Work(WorkPage {
        entries: entries.collect(),
        older: (start > 0).then(|| Cursor(format!("line-{start}"))),
        newer: Some(Cursor(format!("line-{end}"))),
        state: WorkState::Ok,
        skipped: if start == 0 && ask.at != At::Newest {
            14
        } else {
            0
        },
    })
}

pub fn block(work: &Work, ask: &BlockAsk) -> Reply {
    let Some(lines) = work.transcripts.get(&ask.subagent) else {
        return Reply::Block(BlockText::default());
    };
    let line = &lines[place(&ask.cursor)];
    let start = usize::try_from(ask.offset).unwrap();
    let end = line.text.len().min(start + 20_000);
    Reply::Block(BlockText {
        text: line.text[start..end].into(),
        next: (end < line.text.len()).then_some(end as u64),
        state: WorkState::Ok,
    })
}

/// Whether an agent has a part in an entry.
pub fn is_with(item: &Item, agent: &Address) -> bool {
    let is_author =
        |from: &murmur_core::Label| *from == agent.agent && item.machine == agent.machine;
    match &item.event {
        Event::Message(message) => {
            message.to == *agent
                || matches!(&message.from, murmur_proto::Sender::Agent(from) if is_author(from))
        }
        Event::Answer(answer) => is_author(&answer.from),
        Event::Question(question) => is_author(&question.from),
        _ => false,
    }
}

/// Messages from and to the agent, one of which is also in its transcript.
pub fn talks() -> Vec<Item> {
    use murmur_proto::{Answer, Delivery, Question};
    let to = (1, "api-review@station");
    let mut human = data::message(
        900,
        (1, "station", ""),
        to,
        40,
        "Check that every handler in routes.rs returns the documented error codes.",
    );
    human.state = Some(Delivery::Delivered);
    let mut asked = data::message(
        901,
        (3, "laptop", "docs"),
        to,
        30,
        "Please also add the new code `page.offline` to the table. <img src=x onerror=alert(1)>",
    );
    asked.state = Some(Delivery::Delivered);
    let mut told = data::message(
        902,
        (1, "station", "api-review"),
        (3, "docs@laptop"),
        20,
        &"The table has it now. Can you check the wording of the new rows before I go on? "
            .repeat(9),
    );
    told.state = Some(Delivery::Queued);
    let mut foreign = data::message(
        903,
        (2, "build-box", "bench"),
        to,
        12,
        "Our client reads these codes too. Please tell us before one goes away.",
    );
    foreign.state = Some(Delivery::Delivered);
    foreign.other_human = Some("ann".into());
    let answer = Event::Answer(Answer {
        from: data::label("api-review"),
        to: human.id,
        group: None,
        text: "All 31 codes are documented now.".into(),
    });
    let question = Event::Question(Question {
        from: data::label("api-review"),
        text: "Should I also remove the two codes that nothing uses?".into(),
        why: "Old clients may still know them".into(),
        options: vec!["Yes".into(), "No".into()],
    });
    vec![
        data::event(905, (1, "station"), 3, question),
        data::event(904, (1, "station"), 5, answer),
        foreign,
        told,
        asked,
        human,
    ]
}
