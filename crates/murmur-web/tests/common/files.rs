//! Files of every kind that the viewer knows, by their hash.

use murmur_proto::{Attachment, Event};

use super::{
    World,
    data::{LARGE, LOG_HASH, message, samples},
};

pub const WAVE: u8 = 0xa6;
const README: &str = "# The shop\n\nAll that **customers** see is here. See [the standard](https://example.com/codes).\n\n- [x] Pay by card\n- [ ] Refunds\n\n| Page | Words |\n|---|---|\n| Home | 120 |\n| Basket | 80 |\n\n```rust\nfn main() { println!(\"hello\"); }\n```\n\n> Ask before you change a price.\n";

/// The content of a received file, by its hash.
pub fn file(hash: &[u8; 32]) -> (&'static str, Vec<u8>) {
    if *hash == LOG_HASH {
        return (
            "bench results <1>.html",
            b"<script>bad()</script>".repeat(20_000),
        );
    }
    assert!(hash.iter().all(|byte| *byte == hash[0]), "unknown file");
    match hash[0] {
        0xcd => ("large.bin", vec![7; LARGE]),
        0xa1 => ("plan.pdf", samples::pdf(2, 200.0, 100.0)),
        0xa2 => ("README.md", README.into()),
        0xa3 => ("routes.rs", include_bytes!("../../src/routes.rs").to_vec()),
        0xa4 => ("prices of the shop.csv", prices().into()),
        0xa5 => ("manual.pdf", samples::pdf(14, 595.0, 842.0)),
        WAVE => ("silence.wav", silence()),
        0xa7 => ("old.pdf", b"%PDF-1.7 and nothing else".to_vec()),
        0xa8 => ("parts.bin", vec![0; 900]),
        _ => panic!("unknown file"),
    }
}

fn prices() -> String {
    let rows = (1..=1200).map(|n| {
        let (euros, cents, stock) = (n % 90 + 2, n * 7 % 100, n * 13 % 400);
        format!("{n},Coffee number {n},\"{euros}.{cents:02}\",{stock},\"A bag with 250 g, made for shop {}\"\n", n % 7)
    });
    "Number,Name,Price,Stock,About\n".to_owned() + &rows.collect::<String>()
}

/// Two seconds in which nothing can be heard.
fn silence() -> Vec<u8> {
    const RATE: u32 = 8000;
    let length = RATE * 2;
    let mut wave = b"RIFF".to_vec();
    wave.extend((36 + length).to_le_bytes());
    wave.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wave.extend(RATE.to_le_bytes());
    wave.extend(RATE.to_le_bytes());
    wave.extend(b"\x01\0\x08\0data");
    wave.extend(length.to_le_bytes());
    wave.resize(wave.len() + length as usize, 128);
    wave
}

/// A message with one file of each kind, as an agent sends it.
pub fn show(world: &mut World) {
    let mut item = message(
        690,
        (1, "station", "api-review"),
        (1, "api-review@station"),
        1,
        "These are all files of the shop.",
    );
    if let Event::Message(message) = &mut item.event {
        let attached = |hash: u8| {
            let (name, content) = file(&[hash; 32]);
            let media_type = match name.rsplit('.').next() {
                Some("pdf") => "application/pdf",
                Some("md") => "text/markdown",
                Some("csv") => "text/csv",
                Some("wav") => "audio/wav",
                _ => "application/octet-stream",
            };
            Attachment {
                hash: [hash; 32],
                size: content.len() as u64,
                name: name.into(),
                media_type: media_type.into(),
            }
        };
        message.attachments = (0xa2..=0xa8).map(attached).collect();
        message.attachments.push(Attachment {
            hash: [0xee; 32],
            name: "login page.png".into(),
            size: 184_000,
            media_type: "image/png".into(),
        });
    }
    world.history.insert(0, item);
}
