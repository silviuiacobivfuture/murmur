//! Connections, rooms, machines, agents and messages.

use super::{Explanation, entry};

const AGAIN: &str = "Try again.";
const DOCTOR: &str = "Run `murmur doctor` on both machines.";
const UPDATE: &str = "Run `murmur update` on both machines. Then run `murmur service restart`.";
pub(super) const NEW_PASSWORD: &str = "If you forgot your murmur password, run `murmur password forgot` on one of your machines. The new one counts after 24 hours.";

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "net.bind",
        "murmur could not open the UDP port on which other machines reach it.",
        &["Run `murmur doctor` to see which program uses the port."],
    ),
    entry(
        "net.frame_too_large",
        "A single message was larger than murmur accepts.",
        &["Send the content as a file: `murmur send <to> --file <path>`."],
    ),
    entry(
        "net.incompatible",
        "The other machine sent something this version of murmur cannot read.",
        &[UPDATE],
    ),
    entry(
        "net.invalid_key",
        "The key that identifies this machine is damaged.",
        &[
            "Restore murmur's data folder from a backup.",
            "Otherwise run `murmur leave` and join the room again.",
        ],
    ),
    entry(
        "net.lost",
        "The connection to another machine ended. This is normal when a machine sleeps or changes networks.",
        &[
            "Wait. murmur reconnects by itself and sends what is missing.",
            DOCTOR,
        ],
    ),
    entry(
        "net.not_member",
        "The other machine refused this one. Most likely this machine was removed from the room. It can also be that the other machine was offline when this one joined, and has not heard of it yet.",
        &[
            "If it was offline until now, wait a minute. It catches up by itself.",
            "Otherwise run `murmur leave`. Then run `murmur join`. Leaving deletes the history on this machine, and joining brings back what the room has.",
        ],
    ),
    entry(
        "net.unreachable",
        "Another machine did not answer. It may be off, asleep, disconnected from the tailnet or not running murmur. Messages for it wait here.",
        &[
            "Turn the machine on. Waiting messages then arrive by themselves.",
            "If it is on, run `murmur doctor` there.",
            "If you wanted to restore a backup, nothing came back. Run the command again when one of your other machines is on.",
        ],
    ),
    entry(
        "net.wrong_machine",
        "A machine answered with a different key than the one that joined. This happens after reinstalling it, and would also happen if something pretended to be it.",
        &[
            "If you reinstalled it, run `murmur machines remove <machine>`. Then join it again.",
            "If you did not, check which machine has that tailnet address.",
        ],
    ),
    entry(
        "pair.internal",
        "A cryptographic step failed while joining.",
        &[AGAIN, DOCTOR],
    ),
    entry(
        "pair.malformed",
        "The other machine sent something unreadable while joining.",
        &[UPDATE],
    ),
    entry(
        "pair.password_too_short",
        "The password is too short to be safe.",
        &["Use several unrelated words."],
    ),
    entry(
        "pair.rejected",
        "That is not the password of murmur there. For safety, murmur cannot tell a wrong password from tampering.",
        &[
            "Type it again, and check Caps Lock and the keyboard layout.",
            NEW_PASSWORD,
        ],
    ),
    entry(
        "pair.throttled",
        "There were too many wrong passwords or PINs, so new attempts are blocked for a while. This stops guessing. The count survives a restart for PINs.",
        &[
            "Wait for the time shown in the error. Then try again.",
            NEW_PASSWORD,
            "If the PIN is forgotten, run `murmur pin reset`.",
        ],
    ),
    entry(
        "password.mismatch",
        "The two passwords that you typed are different, so murmur did not use them.",
        &["Run the command again."],
    ),
    entry(
        "password.missing",
        "No password was entered.",
        &[
            "Type your murmur password, or pipe it to --password-stdin.",
            NEW_PASSWORD,
        ],
    ),
    entry(
        "room.already_joined",
        "This machine is in a room already, or in this very one. To be in one more, you must ask for it.",
        &[
            "Run `murmur status` to see the rooms of this machine.",
            "To switch instead, run `murmur leave` first. It deletes the room's data from this machine.",
        ],
    ),
    entry(
        "room.ambiguous",
        "Several rooms fit, because names can repeat.",
        &[
            "To join one, run `murmur join <room> --through <machine>`.",
            "For one that this machine is in, use the beginning of its ID. `murmur status` shows it.",
        ],
    ),
    entry(
        "room.join_incomplete",
        "The password was right, but then nothing more arrived from the room.",
        &["Keep both machines online. It continues by itself."],
    ),
    entry(
        "room.none",
        "This machine has not created or joined a room, so there is nobody to exchange with.",
        &["Run `murmur setup`."],
    ),
    entry(
        "room.none_found",
        "None of your other machines offered a room. murmur asks only online machines of the same tailnet user, and never tagged ones.",
        &[
            "Check that murmur runs on the other machine: `murmur status` there.",
            DOCTOR,
            "If one of the machines is tagged or belongs to another user, name it directly: `murmur join --through <address>`.",
        ],
    ),
    entry(
        "room.not_found",
        "Your other machines answered, but none has a room with that name.",
        &[
            "Run `murmur status` on the other machine to see the exact name.",
            "Name the machine directly: `murmur join --through <address>`.",
        ],
    ),
    entry(
        "room.not_offered",
        "The machine you named answered, but it has no room to join.",
        &["Run `murmur status` there. If it has no room, run `murmur setup` there first."],
    ),
    entry(
        "room.removed",
        "Another machine removed this one from the room. It no longer receives anything.",
        &["Run `murmur leave`. Then run `murmur join` to come back with a new key."],
    ),
    entry(
        "name.invalid",
        "Names of machines, agents and rooms have 1 to 63 lowercase letters, digits or hyphens, and do not start or end with a hyphen.",
        &["Choose a name such as build-box."],
    ),
    entry(
        "address.invalid",
        "An agent's address names the agent and its machine, such as reviewer@laptop. @all is every agent of the room, and @shop those of the project SHOP.",
        &["Run `murmur agents` to see all addresses."],
    ),
    entry(
        "machine.alone",
        "The room has only this machine.",
        &["Run `murmur setup` on another machine. Choose to join."],
    ),
    entry(
        "machine.is_this",
        "A machine cannot remove itself.",
        &["Run `murmur leave` to leave the room."],
    ),
    entry(
        "machine.name_taken",
        "Another machine in the room already has that name.",
        &["Choose another name, or rename the other one with `murmur machines rename`."],
    ),
    entry(
        "machine.unknown",
        "No machine in the room has that name. It may have been renamed or removed.",
        &["Run `murmur machines` to see the current names."],
    ),
    entry(
        "agent.name_taken",
        "Another agent on the same machine has that name.",
        &["Choose another name."],
    ),
    entry(
        "agent.not_enabled",
        "This Claude instance does not take part in murmur. Agents take part only after somebody enables them.",
        &["Run /murmur in that Claude session."],
    ),
    entry(
        "agent.unnamed",
        "Messages written by you skip approval. When a command runs inside Claude Code, murmur therefore needs to know which agent is sending.",
        &["Add --as <name>, with the agent's name from `murmur agents`."],
    ),
    entry(
        "group.unknown",
        "A message can go to @all, or to the agents of a project, such as @shop for the project SHOP. No agent here has a project with this name.",
        &["Run `murmur room` to see who works in which project."],
    ),
    entry(
        "policy.unknown",
        "The receive policies are ask, auto, inbox and block.",
        &["Run `murmur policy --help` to see what each one does."],
    ),
    entry(
        "question.too_many",
        "An agent asked the Human so much that its new questions are refused until some are answered.",
        &["Run `murmur questions` to read and answer them."],
    ),
    entry(
        "approval.already_decided",
        "Somebody already answered this message, possibly on another screen, or murmur delivered it. The first answer counts.",
        &["Run `murmur history` to see the outcome."],
    ),
    entry(
        "message.empty",
        "A message needs a text or a file.",
        &["Add a text, pipe one in, or add --file <path>."],
    ),
    entry(
        "message.too_long",
        "The text is longer than murmur accepts in one message.",
        &["Send it as a file: `murmur send <to> --file <path>`."],
    ),
    entry(
        "message.unknown",
        "No message has that ID here.",
        &["Copy the ID from `murmur history`."],
    ),
    entry(
        "history.position",
        "That is not a position in the history.",
        &["Copy the position from the end of the previous page."],
    ),
    entry(
        "item.ambiguous",
        "The short ID fits more than one entry.",
        &["Use the full ID, which --json prints."],
    ),
    entry(
        "item.no_files",
        "The clip holds text, so there is no file to save.",
        &["Run `murmur clip show <id>` to print it."],
    ),
    entry(
        "item.unknown",
        "No entry with that ID was found among the recent ones.",
        &["Copy the ID from the list named in the error."],
    ),
    entry(
        "file.hash",
        "That is not a valid file ID.",
        &["Copy the ID from `murmur files`."],
    ),
    entry(
        "file.not_a_file",
        "You can send only files and folders. A device, for example, is neither.",
        &["Check the path."],
    ),
    entry(
        "clipboard.interrupted",
        "The files you wanted to paste did not all arrive, because the connection to the machine where you copied them ended. murmur keeps what arrived.",
        &[
            "Bring that machine online. murmur then asks you whether to continue.",
            "Or continue yourself with `murmur paste --continue`.",
            "To give it up, run `murmur paste --forget`.",
        ],
    ),
    entry(
        "clipboard.gone",
        "The machine where you copied this no longer has it. Copies are kept for a limited time.",
        &["Copy it again there."],
    ),
    entry(
        "clipboard.busy",
        "You are pasting this already. Large files take a while.",
        &["See how far it is with `murmur status`."],
    ),
    entry(
        "clipboard.replaced",
        "You pasted something newer before this arrived. Only one paste can run at a time.",
        &["There is nothing to do. murmur keeps what arrived for some time."],
    ),
    entry(
        "clipboard.nothing_to_continue",
        "There is no interrupted paste, or you gave it up.",
        &["Run `murmur paste` for what you copied last."],
    ),
    entry(
        "clipboard.no_part",
        "This part is not on the shared clipboard any more. You removed it, or you copied something else since.",
        &["Run `murmur clip show` to see what is there now."],
    ),
    entry(
        "file.unreadable",
        "The file, or something in the folder, could not be read, so nothing was sent. The error names it.",
        &[
            "Check that you may read it.",
            "If a program was just changing it, try again.",
        ],
    ),
    entry(
        "file.cancelled",
        "You stopped this file on its way. murmur keeps the part that arrived, and does not fetch the rest by itself.",
        &["To get the rest, use \"Try again\" in Transfers, or save the file."],
    ),
    entry(
        "file.transfer_over",
        "You wanted to stop a file or to fetch the rest of it. It is not on its way any more, or murmur started again since then.",
        &["Look if the file is there. If not, save it from the message or the clipboard."],
    ),
    entry(
        "file.unavailable",
        "The entry is here, but the file's contents are not, and no machine that has them is online.",
        &["Turn on the machine that sent it. Then try again."],
    ),
    entry(
        "file.unusable",
        "A path you gave cannot be used. The error says why.",
        &["Check the path and its permissions."],
    ),
    entry(
        "net.outdated_here",
        "The other machine runs a newer murmur that no longer speaks the protocol of this one. Both keep their messages until they can connect again.",
        &["Run `murmur update` on this machine."],
    ),
    entry(
        "net.outdated_there",
        "The other machine runs an older murmur whose protocol this one no longer speaks. Both keep their messages until they can connect again.",
        &["Run `murmur update` on the machine named in the error."],
    ),
    entry(
        "room.clock",
        "The clocks of two machines are more than a day apart, or the last change of the password or PIN lies in the future. The newest change wins, so with a wrong clock it is not clear which one that is, and murmur changes nothing.",
        &[
            "Set the date and time automatically on both machines. Then try again.",
            "If this machine is right and alone, turn on another machine of the room and try again.",
            "If one machine keeps showing a wrong time, remove it with `murmur machines remove <machine>`.",
        ],
    ),
];
