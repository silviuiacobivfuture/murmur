//! What happened in the room before now.

use murmur_proto::{Delivery, Direction, Event, Item, Moving, Transfer};

use super::data::{DESK, LAPTOP, Letter, MINUTE, file, item, letter};

pub fn transfers() -> Vec<Transfer> {
    let transfer = |id, direction, machine: &str, name: &str, done, total, failed| Transfer {
        picture: None,
        set: None,
        cancelled: false,
        why: None,
        id,
        direction,
        what: Moving::File,
        machine: machine.parse().unwrap(),
        name: name.into(),
        done,
        total,
        failed,
    };
    vec![
        transfer(
            1,
            Direction::Sending,
            "laptop",
            "design-export.zip",
            48_200_000,
            120_000_000,
            false,
        ),
        transfer(
            2,
            Direction::Receiving,
            "laptop",
            "settings.png",
            184_000,
            184_000,
            false,
        ),
        transfer(
            3,
            Direction::Sending,
            "build-box",
            "packages-0.9.2.tar.zst",
            9_000_000,
            310_000_000,
            true,
        ),
    ]
}

/// Minutes ago, sender, its machine, receiver, group, text and state.
type Said = (
    u64,
    Option<&'static str>,
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static str,
    Delivery,
);

pub fn history(mut items: Vec<Item>) -> Vec<Item> {
    use Delivery::{Delivered, Queued, Rejected};
    let chat: [Said; 9] = [
        (
            140,
            None,
            "desk",
            "frontend@laptop",
            None,
            "Please start with the settings page. The API part is with API refactor on desk.",
            Delivered,
        ),
        (
            131,
            Some("frontend"),
            "laptop",
            "reviewer@desk",
            None,
            "The layout change is ready for review: 14 files, mostly in settings/. The risky part is the form state.",
            Delivered,
        ),
        (
            120,
            Some("reviewer"),
            "desk",
            "frontend@laptop",
            None,
            "Looks good overall. Three comments:\n\n1. useForm keeps a stale copy after a reset.\n2. The save button is enabled while saving.\n3. The error text has no link to its field.",
            Delivered,
        ),
        (
            60,
            None,
            "desk",
            "frontend@laptop",
            Some("web"),
            "Code freeze at 17:00 today. Finish what you have and push it.",
            Delivered,
        ),
        (
            60,
            None,
            "desk",
            "design-tokens@laptop",
            Some("web"),
            "Code freeze at 17:00 today. Finish what you have and push it.",
            Delivered,
        ),
        (
            60,
            None,
            "desk",
            "reviewer@desk",
            Some("web"),
            "Code freeze at 17:00 today. Finish what you have and push it.",
            Delivered,
        ),
        (
            32,
            Some("frontend"),
            "laptop",
            "reviewer@desk",
            None,
            "All three are fixed. The browser tests are running now.",
            Delivered,
        ),
        (
            20,
            None,
            "laptop",
            "release@build-box",
            None,
            "Build 0.9.2 again once the settings page is merged.",
            Queued,
        ),
        (
            15,
            Some("reviewer"),
            "desk",
            "release@build-box",
            None,
            "The changelog for 0.9.2 is missing the settings page.",
            Rejected,
        ),
    ];
    for (index, (ago, from, on, to, group, text, state)) in chat.into_iter().enumerate() {
        let one = Letter {
            from,
            on,
            to,
            group,
            text,
            state,
        };
        let same_send = index as u64 * 10;
        items.push(letter(800 + index as u64, ago * MINUTE - same_send, &one));
    }
    let clips = [
        (
            1,
            "desk",
            "ssh dev@build-box 'journalctl -u builder -n 200'",
        ),
        (
            9,
            "laptop",
            "fn expires_at(&self) -> u64 {\n    self.created_at + self.lifetime.as_millis() as u64\n}",
        ),
        (44, "desk", "https://example.org/design/settings?frame=12"),
    ];
    for (index, (ago, on, text)) in clips.into_iter().enumerate() {
        let id = if on == "desk" { DESK } else { LAPTOP };
        items.push(item(
            id,
            on,
            700 + index as u64,
            ago * MINUTE,
            Event::ClipText(text.into()),
        ));
    }
    let files = vec![
        file("trace.json", 2_400_000),
        file("flamegraph.svg", 310_000),
    ];
    items.push(item(
        LAPTOP,
        "laptop",
        710,
        25 * MINUTE,
        Event::ClipFiles(files),
    ));
    items.extend((0..2_600).map(older));
    items.sort_by_key(|item| std::cmp::Reverse((item.timestamp, item.id)));
    items
}

/// Weeks of earlier work, for lists with thousands of entries.
fn older(n: u64) -> Item {
    let ago = (180 + n * 11) * MINUTE;
    if n.is_multiple_of(3) {
        let text = format!("cargo test -p service-{} -- --nocapture", n % 40);
        return item(DESK, "desk", 10_000 + n, ago, Event::ClipText(text));
    }
    let text = format!(
        "Step {} of the migration is done. {}",
        n,
        "All checks pass. ".repeat((n % 7) as usize)
    );
    let (from, on, to) = if n.is_multiple_of(2) {
        ("frontend", "laptop", "reviewer@desk")
    } else {
        ("reviewer", "desk", "frontend@laptop")
    };
    letter(
        10_000 + n,
        ago,
        &Letter {
            from: Some(from),
            on,
            to,
            group: None,
            text: text.trim(),
            state: Delivery::Delivered,
        },
    )
}
