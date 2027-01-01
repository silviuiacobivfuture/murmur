//! Files of every kind in a chat. The daemon writes them where it is asked to.

use std::path::Path;

use murmur_proto::{Attachment, Event, Reply};

use super::{State, chat, data};

#[path = "../../../murmur-view/src/samples.rs"]
mod samples;

const NAMES: [&str; 9] = [
    "plan.md",
    "codes.rs",
    "prices.csv",
    "offer.pdf",
    "login page.png",
    "call.ogg",
    "model.bin",
    "notes.txt",
    "empty.txt",
];

const PLAN: &str = "# The plan\n\nFirst we look at the **error codes**. See [the guide](https://example.com/guide).\n\n- [x] Read the handlers\n- [ ] Write the missing codes\n\n| Handler | Codes |\n|---|---|\n| login | 4 |\n| refunds | 12 |\n\n```rust\nfn main() {\n    let code = 42; // the answer\n}\n```\n\n> A code that is not in the guide is a bug.\n\nThe codes must be in the guide before the release.\n";

pub fn contents(name: &str) -> Vec<u8> {
    match name {
        "plan.md" => PLAN.into(),
        "codes.rs" => "//! Which codes there are.\n\n/// Says what went wrong.\npub fn status(code: Code) -> u16 {\n    match code {\n        Code::TokenExpired => 401, // it is too old\n        Code::TooMany => 429,\n        _ => panic!(\"no such code\"),\n    }\n}\n".into(),
        "prices.csv" => {
            let rows = (1..=300).map(|row| format!("Part {row},{},piece\n", row * 3));
            format!("Name,Price,Unit\n{}", rows.collect::<String>()).into()
        }
        "offer.pdf" => samples::pdf(14, 595.0, 842.0),
        "call.ogg" => [b"OggS\0\x02".as_slice(), &[0; 64]].concat(),
        "model.bin" => vec![0, 159, 1, 2, 3, 0, 255, 254],
        "notes.txt" => "one line of words\nanother line of words\nthe end\n".into(),
        _ => Vec::new(),
    }
}

/// The chat with one message, which has all of them.
pub fn chat() -> State {
    let mut state = chat::chat();
    let files: Vec<Attachment> = NAMES
        .iter()
        .map(|name| data::file(name, contents(name).len() as u64))
        .map(|mut file| {
            if file.name == "login page.png" {
                file.size = 184_000;
            }
            file
        })
        .collect();
    // Alone, so that all of them can be seen.
    state.history.retain_mut(|item| match &mut item.event {
        Event::Message(message) if !message.attachments.is_empty() => {
            message.attachments.clone_from(&files);
            true
        }
        _ => false,
    });
    state
}

/// As the daemon does it, for the files here.
pub fn save(folder: &Path, hash: [u8; 32]) -> Reply {
    let file = NAMES.iter().find(|name| data::file(name, 0).hash == hash);
    let Some(name) = file.filter(|_| folder.is_dir()) else {
        let path = folder.join("trace-2.json");
        return Reply::Saved { path };
    };
    let path = folder.join(name);
    std::fs::write(&path, contents(name)).unwrap();
    Reply::Saved { path }
}
