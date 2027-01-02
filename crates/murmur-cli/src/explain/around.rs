//! People on the same net who share no room.

use super::{Explanation, entry};

pub const ENTRIES: &[Explanation] = &[
    entry(
        "around.already_in",
        "This machine is in the room that you asked for. So nobody has to let you in.",
        &["Run `murmur room list` to see your rooms."],
    ),
    entry(
        "around.asked",
        "One request of yours still waits for this room or this person.",
        &[
            "Run `murmur around requests` to see it.",
            "To change the reason, take it back with `murmur around take-back <id>`. Then ask again.",
        ],
    ),
    entry(
        "around.busy",
        "The other person takes no request from you now. 3 can wait at once, and 10 can come in a day.",
        &[
            "Wait until they answer, or try again tomorrow.",
            "Or ask the person in another way.",
        ],
    ),
    entry(
        "around.gone",
        "The owner does not show this room or this name any more. Or another machine has the address now.",
        &["Run `murmur around` to look again."],
    ),
    entry(
        "around.name_taken",
        "Each person in a room has a name of their own. Somebody there has yours, or has an invitation for it.",
        &["Ask again with another name: `murmur around ask-join <room> --as <name> --why <text>`."],
    ),
    entry(
        "around.no_answer",
        "You can enter a room only after its owner says yes.",
        &["Run `murmur around requests` to see the state of your request."],
    ),
    entry(
        "around.over",
        "Somebody answered this request or took it back. Or nobody answered it in time.",
        &["Run `murmur around requests` to see what is still open."],
    ),
    entry(
        "around.too_many",
        "You can have 30 requests to others on your net, with the answers that you did not put away.",
        &["Run `murmur around requests`. Then run `murmur around take-back <id>` for old ones."],
    ),
    entry(
        "around.unknown",
        "You have no request with this ID. Perhaps you took it back, or the person is in your room now.",
        &["Run `murmur around requests` to see all."],
    ),
];
