//! What a machine tells about itself, and what fills its disks.

use super::{Explanation, entry};

pub const ENTRIES: &[Explanation] = &[
    entry(
        "disk.no_folder",
        "The folder is not on that machine, or the path is not complete.",
        &[
            "Give the full path, such as /home/ann.",
            "Run `murmur machines show` to see the disks.",
        ],
    ),
    entry(
        "disk.no_result",
        "murmur keeps the last three scans, and only folders that are large enough.",
        &["Scan the folder itself, for example with `murmur machines disk laptop /home`."],
    ),
    entry(
        "disk.not_here",
        "The folder is on a network drive, or the system only shows it and stores nothing there.",
        &["Scan it on the machine that has the disk."],
    ),
    entry(
        "disk.scan_runs",
        "A machine does one scan at a time, so that it stays fast.",
        &[
            "Wait until the scan ends.",
            "To stop it, run `murmur machines disk --stop`.",
        ],
    ),
    entry(
        "machine.away",
        "Each machine measures itself, and that one is not connected.",
        &["Switch it on. Then check with `murmur status` that it is connected."],
    ),
    entry(
        "machine.busy",
        "The machine already answers as many views as it can.",
        &["Close other windows that show this machine. Then try again."],
    ),
    entry(
        "machine.disk_full",
        "Little space is left on a disk. Programs fail when they cannot write.",
        &[
            "Run `murmur machines disk` to see what fills it.",
            "Delete or move what you do not need. murmur deletes nothing by itself.",
            "To change the limit, run `murmur machines warnings --disk 5%`.",
        ],
    ),
    entry(
        "machine.memory_short",
        "Almost no memory is left. The machine becomes slow, or the system ends programs.",
        &[
            "Run `murmur machines show` to see the largest programs. Close some of them.",
            "To change the limit, run `murmur machines warnings --memory 3%`.",
        ],
    ),
    entry(
        "machine.no_notices",
        "No program shows the notifications of murmur on that machine. Copy and paste with the keys still work.",
        &[
            "Run `murmur doctor` on that machine. It names the program that is missing.",
            "Or let murmur draw them: run `murmur notifications style murmur` there.",
        ],
    ),
    entry(
        "machine.not_yours",
        "Only the owner of a machine can see what it is and what it does.",
        &["Run `murmur machines` to see which machines are yours."],
    ),
    entry(
        "machine.outdated",
        "That machine has a version of murmur that cannot tell about itself.",
        &["Run `murmur update --everywhere`. Then try again."],
    ),
    entry(
        "machine.pin_needed",
        "Names of files can say much about you. So other machines see them only in a room with a PIN.",
        &[
            "Run `murmur pin set`. Then try again.",
            "Without a PIN, start the scan on the machine that has the disk.",
        ],
    ),
    entry(
        "machine.silent",
        "The machine had no time to measure itself.",
        &["Try again in a few seconds."],
    ),
    entry(
        "machine.too_hot",
        "A part is as hot as its maker allows. The machine becomes slow, or switches itself off.",
        &[
            "Make sure that air gets in and out.",
            "Run `murmur machines show` to see which programs are busy.",
            "To switch this warning off, run `murmur machines warnings --heat off`.",
        ],
    ),
    entry(
        "log.missed",
        "The disk was too slow, so murmur did not write some records into its log. Nothing else is missing: messages and files have their own place.",
        &[
            "There is nothing to do if this happens once.",
            "If it happens often, look at the disk of this machine with `murmur machines`.",
        ],
    ),
];
