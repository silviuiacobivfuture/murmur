//! Backups, restoring them, and a machine that is lost.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "backup.apart",
        "A room came back from a backup, and a machine of before still has its own copy of it. Both have the same name, and nothing passes between them.",
        &[
            "Run `murmur leave` in that room on the machine that the message names. Then run `murmur join` there.",
            "To keep the copy of that machine instead, leave the room on the others and join through that machine.",
        ],
    ),
    entry(
        "backup.damaged",
        "The file was cut or changed after murmur wrote it. murmur reads all of a backup before it uses any of it, so nothing changed.",
        &[
            "Run `murmur backup list` and use another backup.",
            "Copy the file again if it came from another disk.",
        ],
    ),
    entry(
        "backup.disk_full",
        "There is not enough space for the backup. murmur deleted the part that it had written.",
        &[
            "Free some space, or choose another disk with `murmur backup auto on --folder <folder>`.",
            "Leave out sent and received files: `murmur backup auto on --files off`.",
        ],
    ),
    entry(
        "backup.exists",
        "A file with this name is there. murmur never writes over a file.",
        &["Choose another name, or give only the folder."],
    ),
    entry(
        "backup.folder",
        "murmur cannot put a backup there. The folder is not there, or its path is not a full one.",
        &["Connect the disk, or choose a folder that is there."],
    ),
    entry(
        "backup.late",
        "Automatic backups are on, and there was no new one for 7 days.",
        &[
            "Run `murmur backup list` to see what is wrong.",
            "Run `murmur backup` to make one now.",
        ],
    ),
    entry(
        "backup.newer",
        "A newer murmur made this backup. This one does not know all that is in it.",
        &["Run `murmur update`, then run `murmur restore` again."],
    ),
    entry(
        "backup.no_password",
        "Each backup is encrypted, and the automatic ones have no password yet.",
        &["Run `murmur backup auto on` and choose one."],
    ),
    entry(
        "backup.no_place",
        "One of your other machines cannot keep a copy of the backup, because its disk is almost full.",
        &[
            "Free some space on that machine. murmur tries it again.",
            "Turn the copies off: `murmur backup auto on --copies off`.",
        ],
    ),
    entry(
        "backup.not_one",
        "This file is not a backup of murmur.",
        &["Choose a file that ends with .murmur-backup."],
    ),
    entry(
        "backup.not_restored",
        "Something failed while murmur prepared the restore. The data of this machine did not change.",
        &["Correct what the message says, then run `murmur restore` again."],
    ),
    entry(
        "backup.nothing",
        "This machine is in no room, so there is nothing to back up.",
        &["Run `murmur setup` to create or join a room."],
    ),
    entry(
        "backup.password",
        "The password does not open this backup. A backup has the password that you chose for it. It can be another one than your murmur password.",
        &[
            "Try the password that you had when the backup was made.",
            "Nobody can open a backup without its password. If you do not know it, use another backup.",
        ],
    ),
    entry(
        "backup.read",
        "murmur cannot read the file.",
        &["Check the path, the permissions, and that the disk is connected."],
    ),
    entry(
        "backup.running",
        "A backup or a restore is running on this machine.",
        &["Wait until it is ready, then try again."],
    ),
    entry(
        "backup.still_there",
        "You want to go on from the backup alone, and machines of that time still answer. They would have another copy of each room.",
        &[
            "Run `murmur restore <file> --through <machine>` to log in through one of them.",
            "If all of them are lost, name each one with `--lost <machine>`.",
        ],
    ),
    entry(
        "backup.this_machine",
        "You cannot say that the machine in front of you is lost.",
        &["Run `murmur machines lost <machine>` on another machine of yours."],
    ),
    entry(
        "backup.unknown_machine",
        "None of your machines has this name. Perhaps somebody removed it already.",
        &["Run `murmur machines` to see the names."],
    ),
    entry(
        "backup.write",
        "murmur could not write the backup.",
        &["Check the permissions of the folder, then run `murmur backup` again."],
    ),
];
