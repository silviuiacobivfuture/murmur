//! The command line, the daemon, storage, the service and the system.

use super::{Explanation, entry};

const AGAIN: &str = "Try again.";
const DOCTOR: &str = "Run `murmur doctor`, which checks every layer and names one fix per problem.";
const REPORT: &str = "If it repeats, report it with the output of `murmur doctor`.";
const RESTART: &str = "Run `murmur service restart`.";

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "cli.by_hand",
        "Agents can ask murmur to move a role or to start a Claude. So only you can accept that, by hand.",
        &[
            "Type the command yourself in a terminal, outside Claude Code and without --json.",
            "Or do it in the window of `murmur ui`, on the page, or on your phone.",
        ],
    ),
    entry(
        "cli.declined",
        "You answered no to a confirmation, so murmur changed nothing.",
        &["If you want the change, run the command again. In scripts, add --yes."],
    ),
    entry(
        "cli.input",
        "murmur could not read the text or password from standard input. Texts must be valid UTF-8.",
        &["Send data that is not plain text as a file: `murmur send <to> --file <path>`."],
    ),
    entry(
        "cli.interrupted",
        "You pressed Ctrl+C or closed the input before the command finished.",
        &["Run it again. Every command, including setup, is safe to repeat."],
    ),
    entry(
        "cli.needs_input",
        "The command needs a value or a confirmation, but there is no terminal to ask on, or --json was used. murmur then never waits for an answer that cannot come.",
        &["Give the value with the flag named in the error."],
    ),
    entry(
        "cli.output",
        "The result could not be written to standard output.",
        &["Check that the disk is not full and that the file you redirect to is writable."],
    ),
    entry(
        "cli.terminal",
        "murmur asks for passwords without showing them, and this terminal does not let it read what you type.",
        &[
            "Open a new terminal window. Run the command there. To finish the setup: `murmur setup`.",
        ],
    ),
    entry(
        "cli.usage",
        "The command line has a word or option that murmur does not know, or something is missing.",
        &["Run the command with --help to see what it accepts."],
    ),
    entry(
        "docs.unknown",
        "The guide has no page with that name, and no page mentions that word.",
        &["Run `murmur docs` to list the pages, or `murmur --help` to list the commands."],
    ),
    entry(
        "explain.unknown",
        "murmur has no error code with that name. Codes have two parts, such as tailnet.shields_up.",
        &["Run `murmur explain` to list all codes."],
    ),
    entry(
        "daemon.busy",
        "The daemon serves 256 local programs at once, and that many are connected. Each open window, phone and waiting agent counts, so normally there are only a few.",
        &[
            "Close what you do not need. Then try again.",
            RESTART,
            REPORT,
        ],
    ),
    entry(
        "daemon.disconnected",
        "The daemon stopped or restarted while a command was waiting for it. It is not known if the daemon did what you asked.",
        &[
            "Check the result with `murmur history`. If it is not there, try again.",
            DOCTOR,
        ],
    ),
    entry(
        "daemon.internal",
        "Something failed inside the daemon. This is a bug in murmur.",
        &[AGAIN, REPORT],
    ),
    entry(
        "daemon.io",
        "The daemon's local socket exists but could not be used. Only the user who started the daemon may open it.",
        &[
            "Run murmur as the same user as the daemon, without sudo.",
            RESTART,
        ],
    ),
    entry(
        "daemon.malformed",
        "The daemon and this command do not understand each other. Usually one of them was updated and the other was not restarted.",
        &[RESTART],
    ),
    entry(
        "daemon.not_running",
        "Nothing answers on the daemon's local socket. The daemon does all the work, so commands cannot do anything without it.",
        &[
            "Run `murmur service enable` to start it now and at every login.",
            "If it stops again at once, run `murmur daemon` in a terminal to see why.",
        ],
    ),
    entry(
        "daemon.outdated",
        "The running daemon and this command have different versions, as happens after an update.",
        &[RESTART],
    ),
    entry(
        "daemon.refused",
        "The daemon refused the request. The error itself says why.",
        &[DOCTOR],
    ),
    entry(
        "daemon.storage",
        "The daemon could not read or write its data folder.",
        &[
            "Check that you own the folder and that the disk has free space.",
            DOCTOR,
        ],
    ),
    entry(
        "daemon.path_too_long",
        "Programs on this machine talk to the daemon through a socket, and systems limit its path to about 100 characters. The folder it is in has a longer name.",
        &[
            "Set MURMUR_SOCKET to a shorter path, where every murmur program gets it.",
            RESTART,
        ],
    ),
    entry(
        "daemon.not_yours",
        "Programs on this machine talk to the daemon through a socket. It is in a folder that other users can write to, and one of them has put a folder or program of their own there. murmur stops, because it would send your password and PIN to that program.",
        &[
            "Set MURMUR_SOCKET to a path in a folder of your own, such as ~/.murmur/daemon.sock, where every murmur program gets it.",
            RESTART,
        ],
    ),
    entry(
        "daemon.timeout",
        "The daemon accepted the request but did not answer in time. It may be busy with a slow connection, or stuck.",
        &["Try again after a few seconds.", RESTART],
    ),
    entry(
        "daemon.unexpected_reply",
        "The daemon answered with something that does not belong to the request. Usually one of the two was updated and the other was not restarted.",
        &[RESTART],
    ),
    entry(
        "engine.internal",
        "murmur could not encode one of its own events. This is a bug.",
        &[AGAIN, REPORT],
    ),
    entry(
        "engine.overruled",
        "The newest change wins on every machine. The present value has a date so far in the future that nothing can be newer. A machine with a broken clock set it.",
        &[
            "Find that machine: its clock is far in the future.",
            "Remove it with `murmur machines remove <machine>`. Then make the change again.",
        ],
    ),
    entry(
        "message.arrived",
        "You wanted to take back or change a message, and the agent has it already. What an agent read cannot be taken back.",
        &["Write another message that says what is different."],
    ),
    entry(
        "message.ended",
        "You wanted to take back a message, but it does not wait any more. It was denied, rejected, taken back or not delivered in time, so no agent gets it.",
        &["Nothing is left to do. `murmur messages again <id>` sends it as a new message."],
    ),
    entry(
        "message.gone",
        "Only your own messages can be sent again or taken back. This one is not here. murmur deletes old messages, or somebody else wrote it.",
        &["Write it as a new message."],
    ),
    entry(
        "message.too_large",
        "The text and the names of the files together are more than machines can send each other in one piece.",
        &["Send a shorter text, or fewer files at once."],
    ),
    entry(
        "message.too_many_files",
        "One message or clip can hold up to 256 files.",
        &["Send fewer files at once, or pack them into an archive."],
    ),
    entry(
        "message.waits",
        "You wanted to send a message again, but the first one is still on its way. The agent would get the same text twice.",
        &[
            "Wait for it. `murmur history` shows how far it is.",
            "Change it with `murmur messages edit <id>`, or stop it with `murmur messages take-back <id>`.",
        ],
    ),
    entry(
        "service.failed",
        "The system's service manager refused a change, or its file could not be written. The reason comes from the service manager.",
        &[
            "Run `murmur service status` to see what is set up.",
            "On Linux, `journalctl --user -u murmur` shows what the daemon printed.",
        ],
    ),
    entry(
        "service.not_enabled",
        "murmur does not start when you log in. Messages for this machine then wait on the others until you start it.",
        &["Run `murmur service enable`."],
    ),
    entry(
        "service.outdated",
        "The service file starts a different murmur binary than the one you are running, or has old settings.",
        &["Run `murmur service restart` with the murmur you want to keep. It rewrites the file."],
    ),
    entry(
        "service.unsupported",
        "murmur uses systemd user services on Linux, LaunchAgents on macOS and Task Scheduler on Windows. None of them can be used here, as in many containers.",
        &["Start `murmur daemon` from your own startup script."],
    ),
    entry(
        "setup.install_failed",
        "A step of the Tailscale installation failed, or you stopped it. The output of the step is above the error.",
        &[
            "On Arch Linux the list of packages may be old. Run `sudo pacman -Syu`. Then run `murmur setup` again.",
            "Install it yourself from https://tailscale.com/download. Then run `murmur setup` again.",
        ],
    ),
    entry(
        "setup.requirements",
        "Setup checks the machine before it changes anything. A required item is missing, so it stopped.",
        &[
            "Follow the instruction next to each problem. Setup itself can install only Tailscale, after you say yes in a terminal.",
            "Run `murmur setup` again. It continues from there.",
        ],
    ),
    entry(
        "setup.server_address",
        "The address of a private network's server has only a name or IP address, and a port if needed. It uses https, holds no user name or password, and has no path.",
        &[
            "Enter it like https://headscale.example.com or https://headscale.example.com:8443.",
            "A server without a certificate has an address with http. Run `murmur setup` in a terminal to allow it, after a warning.",
        ],
    ),
    entry(
        "setup.server_unreachable",
        "Before Tailscale leaves its network, murmur asks the server for its public key. There was no answer within 8 seconds, or not one of a Tailscale or Headscale server.",
        &[
            "Compare the address with the one your other machines use: `tailscale debug prefs` shows it there as ControlURL.",
            "Open the address in a browser on this machine. A warning there means that its certificate is wrong.",
            "Ask the person who runs the server if it works.",
        ],
    ),
    entry(
        "store.damaged",
        "murmur's data file is damaged, for example after a disk error.",
        &[
            DOCTOR,
            "Other machines still hold the shared history. If this machine cannot recover, run `murmur leave` and join again.",
        ],
    ),
    entry(
        "store.disk_full",
        "There is no space left for new messages and files.",
        &["Free some space. murmur then continues by itself."],
    ),
    entry(
        "store.low_space",
        "The disk is almost full. murmur keeps the last space for messages, so new clips and files are refused until there is more.",
        &["Free some space. murmur then continues by itself."],
    ),
    entry(
        "store.in_use",
        "Another murmur daemon already has the data open. Only one can run at a time.",
        &["Use the running one: `murmur status`.", RESTART],
    ),
    entry(
        "store.io",
        "murmur's data could not be read or written.",
        &["Check that you own the data folder. `murmur doctor` shows where it is."],
    ),
    entry(
        "store.other_format",
        "Another version of murmur wrote the data, in a form that this version cannot read. Usually an older version replaced a newer one. The data was not changed.",
        &[
            "Run `murmur update`.",
            "Otherwise run `murmur leave` and join the room again. Other machines still hold the shared history.",
        ],
    ),
    entry(
        "store.wrong_key",
        "The data on this machine is encrypted with a different key than the one that was found. This happens when only some files were restored from a backup.",
        &[
            "Restore the key file from the same backup as the data.",
            "Otherwise run `murmur leave` and join the room again.",
        ],
    ),
    entry(
        "system.firewall",
        "The firewall of macOS decides for each program whether others may connect to it. It can block murmur although Tailscale works, and for a background program it does not always ask.",
        &[
            "Run `murmur doctor --fix`. It lets murmur through and changes nothing else. Every machine must still prove who it is.",
            "Or allow murmur in System Settings, Network, Firewall, Options.",
        ],
    ),
    entry(
        "system.firewall_failed",
        "murmur asked the firewall of macOS to let it through, which needs an administrator's password. On a Mac that an organisation manages, only its administrator may change this.",
        &["Allow murmur in System Settings, Network, Firewall, Options, or ask the administrator."],
    ),
    entry(
        "system.folder_blocked",
        "murmur cannot write to the folder where it keeps its history and keys.",
        &[
            "Make yourself the owner of the folder. Allow writing.",
            "Do not run murmur with sudo: it leaves files that you cannot open later.",
        ],
    ),
    entry(
        "system.low_space",
        "The disk has too little free space for history and received files.",
        &["Free some space on that disk. Then run the command again."],
    ),
    entry(
        "system.port_blocked",
        "The system does not let murmur open its UDP port.",
        &["Allow murmur in the security settings of this system."],
    ),
    entry(
        "system.port_taken",
        "Other machines connect to murmur on a fixed UDP port, and another program is using it.",
        &[
            "`murmur doctor` shows a command that finds that program. Stop the program.",
            "If it is another murmur, run `murmur service restart`.",
        ],
    ),
    entry(
        "system.unsupported",
        "murmur is built for Linux, macOS and Windows on 64-bit Intel, AMD and ARM processors.",
        &["Use another machine. A phone can use the web page instead: `murmur web enable`."],
    ),
];
