//! Tailscale, connections, sessions, machines, agents and messages.

use super::{Explanation, entry};

const AGAIN: &str = "Try again.";
const DOCTOR: &str = "Run `murmur doctor` on both machines.";
const UPDATE: &str = "Run `murmur update` on both machines, then `murmur service restart`.";
const NEW_PASSWORD: &str = "If it is forgotten, set a new one with `murmur session password` on a machine in the session. That needs the PIN, if there is one.";

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "tailnet.denied",
        "On Linux, Tailscale lets only root and one chosen account, its operator, list, add or switch networks. The operator is a setting of each network, so a new one starts without it.",
        &[
            "Run `sudo tailscale set --operator=$USER` once for this network. Programs that run as you can then control Tailscale too.",
            "Otherwise run the command with sudo yourself.",
        ],
    ),
    entry(
        "tailnet.not_connected",
        "Tailscale is installed but not logged in or turned off. murmur reaches your other machines only through it.",
        &["Run `tailscale up`. For Headscale, add --login-server=<your server URL>."],
    ),
    entry(
        "tailnet.not_installed",
        "murmur connects your machines over Tailscale or Headscale, and the `tailscale` command was not found.",
        &[
            "Run `murmur doctor` for the install command for this system.",
            "Then log in with `tailscale up`, using the same account as on your other machines.",
        ],
    ),
    entry(
        "tailnet.service_down",
        "The `tailscale` command works, but its background service does not answer.",
        &[
            "On Linux, run `sudo systemctl enable --now tailscaled`. Elsewhere, open the Tailscale app.",
        ],
    ),
    entry(
        "tailnet.setting_failed",
        "Tailscale did not accept a change of its settings. On Linux it accepts them only from root or its chosen operator.",
        &["Run `sudo tailscale set --shields-up=false` yourself."],
    ),
    entry(
        "tailnet.shields_unknown",
        "murmur could not find out whether Tailscale blocks incoming connections.",
        &["If other machines cannot reach this one, run `tailscale set --shields-up=false`."],
    ),
    entry(
        "tailnet.shields_up",
        "Tailscale's \"shields up\" setting blocks all incoming connections, so other machines cannot reach murmur here.",
        &["Run `tailscale set --shields-up=false`, or `murmur doctor --fix`."],
    ),
    entry(
        "tailnet.switch_failed",
        "The Tailscale client did not change to the other network. It says why.",
        &[
            "Run `tailscale switch --list` to see the networks it knows.",
            "Run `murmur setup` to log in to one that is missing.",
        ],
    ),
    entry(
        "tailnet.timed_out",
        "The Tailscale service did not answer in time.",
        &["Restart the Tailscale service, then try again."],
    ),
    entry(
        "tailnet.too_old",
        "The installed Tailscale client does not know a command that murmur needs, for example to list its networks. Version 1.96 and newer have it.",
        &["Update Tailscale, then try again."],
    ),
    entry(
        "tailnet.unreadable",
        "Tailscale's status has a form this version of murmur does not know.",
        &["Update both Tailscale and murmur."],
    ),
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
            "Otherwise run `murmur leave` and join the session again.",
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
        "The other machine refused this one. Most likely this machine was removed from the session. It can also be that the other machine was offline when this one joined, and has not heard of it yet.",
        &[
            "If it was offline until now, wait a minute. It catches up by itself.",
            "Otherwise run `murmur leave`, then `murmur join`. Leaving deletes the history on this machine, and joining brings back what the session has.",
        ],
    ),
    entry(
        "net.unreachable",
        "Another machine did not answer. It may be off, asleep, disconnected from the tailnet or not running murmur. Messages for it wait here.",
        &[
            "Turn the machine on. Waiting messages then arrive by themselves.",
            "If it is on, run `murmur doctor` there.",
        ],
    ),
    entry(
        "net.wrong_machine",
        "A machine answered with a different key than the one that joined. This happens after reinstalling it, and would also happen if something pretended to be it.",
        &[
            "If you reinstalled it, run `murmur machines remove <machine>` and join it again.",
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
        "The session password is too short to be safe.",
        &["Use several unrelated words. You need to type it only once per machine."],
    ),
    entry(
        "pair.rejected",
        "The password does not belong to this session. For safety, murmur cannot tell a wrong password from tampering.",
        &[
            "Type it again, and check Caps Lock and the keyboard layout.",
            NEW_PASSWORD,
        ],
    ),
    entry(
        "pair.throttled",
        "There were too many wrong passwords or PINs, so new attempts are blocked for a while. This stops guessing. The count survives a restart for PINs.",
        &[
            "Wait for the time shown in the error, then try again.",
            NEW_PASSWORD,
            "If the PIN is forgotten, run `murmur pin reset`.",
        ],
    ),
    entry(
        "password.mismatch",
        "The new password was typed differently the second time, so it was not used.",
        &["Run the command again."],
    ),
    entry(
        "password.missing",
        "No password was entered.",
        &[
            "Type the session password, or pipe it to --password-stdin.",
            NEW_PASSWORD,
        ],
    ),
    entry(
        "control.locked",
        "A PIN is set for this session. Sending as yourself, approving, and changing policies, machines, phones or the password need it. murmur asks only on a terminal, so that an agent cannot answer.",
        &[
            "Run the command yourself in a terminal.",
            "Or use the murmur window or a paired phone.",
            "If the PIN is forgotten, run `murmur pin reset`.",
        ],
    ),
    entry(
        "pin.already_set",
        "The session has a PIN already. It is the same on all its machines.",
        &["Run `murmur pin change` or `murmur pin remove`."],
    ),
    entry(
        "pin.mismatch",
        "The new PIN was typed differently the second time, so it was not used.",
        &["Run the command again."],
    ),
    entry(
        "pin.needs_terminal",
        "murmur never accepts the PIN from an option, a variable, a file or a pipe, because an agent could use those too.",
        &["Run the command yourself in a terminal, outside Claude Code and without --json."],
    ),
    entry(
        "pin.not_set",
        "The session has no PIN to change or remove.",
        &["Run `murmur pin set` to set one."],
    ),
    entry(
        "pin.too_short",
        "The PIN is too short to resist guessing.",
        &["Choose a longer one. Letters and words work too."],
    ),
    entry(
        "pin.wrong",
        "The PIN does not match the one set for this session. Each wrong attempt adds a delay.",
        &[
            "Try again, after the time shown, if any.",
            "If it is forgotten, run `murmur pin reset`. It asks for the session password instead.",
            "If the password is forgotten too, nothing can prove who you are. Stop murmur with `murmur service stop` and delete its data folder on each machine, then run `murmur setup`. This deletes the history.",
        ],
    ),
    entry(
        "session.already_joined",
        "This machine is already in a session, and a machine belongs to one at a time.",
        &[
            "Run `murmur status` to see the session.",
            "To switch, run `murmur leave` first. It deletes the session's data from this machine.",
        ],
    ),
    entry(
        "session.ambiguous",
        "Several sessions fit. Names can repeat, so murmur asks before it uses a password.",
        &["Run `murmur join <session> --through <machine>`."],
    ),
    entry(
        "session.join_incomplete",
        "The password was right, but then nothing more arrived from the session.",
        &["Keep both machines online. It continues by itself."],
    ),
    entry(
        "session.none",
        "This machine has not created or joined a session, so there is nobody to exchange with.",
        &["Run `murmur setup`."],
    ),
    entry(
        "session.none_found",
        "None of your other machines offered a session. Only online machines of the same tailnet user are asked, never tagged ones.",
        &[
            "Check that murmur runs on the other machine: `murmur status` there.",
            DOCTOR,
            "If one of the machines is tagged or belongs to another user, name it directly: `murmur join --through <address>`.",
        ],
    ),
    entry(
        "session.not_found",
        "Your other machines answered, but none has a session with that name.",
        &[
            "Run `murmur status` on the other machine to see the exact name.",
            "Name the machine directly: `murmur join --through <address>`.",
        ],
    ),
    entry(
        "session.not_offered",
        "The machine you named answered, but it has no session to join.",
        &["Run `murmur status` there. If it has no session, run `murmur setup` there first."],
    ),
    entry(
        "session.removed",
        "Another machine removed this one from the session. It no longer receives anything.",
        &["Run `murmur leave`, then `murmur join` to come back with a new key."],
    ),
    entry(
        "name.invalid",
        "Names of machines, agents, teams and sessions have 1 to 63 lowercase letters, digits or hyphens, and do not start or end with a hyphen.",
        &["Choose a name such as build-box."],
    ),
    entry(
        "address.invalid",
        "An agent's address names the agent and its machine, such as reviewer@laptop. A team is written @team.",
        &["Run `murmur agents` to see all addresses."],
    ),
    entry(
        "machine.alone",
        "The session has only this machine.",
        &["Run `murmur setup` on another machine and choose to join."],
    ),
    entry(
        "machine.is_this",
        "A machine cannot remove itself.",
        &["Run `murmur leave` to leave the session."],
    ),
    entry(
        "machine.name_taken",
        "Another machine in the session already has that name.",
        &["Choose another name, or rename the other one with `murmur machines rename`."],
    ),
    entry(
        "machine.unknown",
        "No machine in the session has that name. It may have been renamed or removed.",
        &["Run `murmur machines` to see the current names."],
    ),
    entry(
        "agent.name_taken",
        "Another agent on the same machine has that name.",
        &["Choose another name."],
    ),
    entry(
        "agent.not_enabled",
        "This Claude instance was not added to murmur. Agents take part only after someone enables them.",
        &["Run /murmur in that Claude session."],
    ),
    entry(
        "agent.unknown",
        "There is no agent with that address. Names follow the title of the Claude session, so they can change.",
        &["Run `murmur agents` to see the current addresses."],
    ),
    entry(
        "agent.unnamed",
        "Messages written by you skip approval. When a command runs inside Claude Code, murmur therefore needs to know which agent is sending.",
        &["Add --as <name>, with the agent's name from `murmur agents`."],
    ),
    entry(
        "team.unknown",
        "The team has no members other than the sender. Teams exist while they have members.",
        &[
            "Run `murmur teams` to see all teams.",
            "Add an agent with `murmur teams add <team> <agent@machine>`.",
        ],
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
        "The message was already allowed, denied or delivered, possibly from another screen. The first answer counts.",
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
        "Only regular files can be sent.",
        &["Check the path. Pack a folder into one file first."],
    ),
    entry(
        "file.unavailable",
        "The entry is here, but the file's contents are not, and no machine that has them is online.",
        &["Turn on the machine that sent it, then try again."],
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
        "session.clock",
        "The clocks of two machines are more than a day apart, or the last change of the password or PIN lies in the future. The newest change wins, so with a wrong clock it is not clear which one that is, and murmur changes nothing.",
        &[
            "Set the date and time automatically on both machines, then try again.",
            "If this machine is right and alone, turn on another machine of the session and try again.",
            "If one machine keeps showing a wrong time, remove it with `murmur machines remove <machine>`.",
        ],
    ),
];
