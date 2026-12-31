//! How a machine makes sure that the Human is behind a request.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "proof.behind",
        "The PIN of the room changed, and the other machine has not heard of the new one yet. So it cannot take your yes for the new one.",
        &[
            "Wait a moment, then try again.",
            "`murmur machines` shows if that machine is there.",
        ],
    ),
    entry(
        "proof.missing",
        "The other machine lets nobody in without a proof that you typed the PIN. The request had none.",
        &[
            "Update murmur on both machines, then try again.",
            "If you did not ask for anything, look for a program or a lost machine that did.",
        ],
    ),
    entry(
        "proof.only_there",
        "Your first yes for a machine needs the password of the room, if you say it from another machine. Nobody typed the password on that machine yet, so it cannot check one. This is so after an update from murmur 0.6 or older, or if it joined with an invitation.",
        &[
            "Go to that machine. For SSH, run `murmur ssh laptop --allow` there, with its own name.",
            "To start agents there, run `murmur agents allow-start on` on that machine.",
            "Type the PIN. After that, you can use the machine from all others.",
        ],
    ),
    entry(
        "proof.password",
        "This is your first yes for that machine from another one. A machine that somebody took can change the PIN for all your machines. It does not know the password, so the password shows that it is you.",
        &[
            "Run the command again in a terminal, and type the password of the room when murmur asks.",
            "Or say yes on that machine itself. The PIN is enough there.",
        ],
    ),
    entry(
        "proof.paused",
        "The PIN of the room is not the one that you had when you said yes for that machine. Somebody with one of your machines could have changed it.",
        &[
            "Say yes again with `murmur ssh laptop --allow` or `murmur agents allow-start on --on laptop`. Give the old PIN or the password of the room.",
            "If you know neither, run the same command on that machine itself.",
            "If you did not change the PIN, remove the machine that you lost with `murmur machines remove`.",
        ],
    ),
    entry(
        "proof.wait",
        "The other machine got too many wrong PINs or passwords, so it takes none for a while.",
        &[
            "Wait, then try again.",
            "If you did not type wrong ones, look for a program or a lost machine that did.",
        ],
    ),
    entry(
        "proof.wrong_password",
        "A machine compares the password with the one that somebody proved on it. It was another one.",
        &[
            "Try again with the password of the room.",
            "If you changed the password while that machine was away, try the one of before.",
            "Or say yes on that machine itself. The PIN is enough there.",
        ],
    ),
    entry(
        "proof.wrong_pin",
        "The other machine checked the PIN itself, and it was wrong.",
        &["Try again with the PIN of this room."],
    ),
];
