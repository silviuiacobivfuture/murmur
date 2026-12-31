//! Reaching another machine by SSH.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "ssh.away",
        "murmur learns from the other machine how to connect to it. That machine is not connected to this one now.",
        &["Turn it on.", "`murmur machines` shows when it is back."],
    ),
    entry(
        "ssh.here",
        "You named the machine that you are on, or the window would connect a machine to itself.",
        &["Name another machine. `murmur machines` lists them."],
    ),
    entry(
        "ssh.no_server",
        "No SSH server answers on that machine. murmur never turns one on, because that needs an administrator and opens the machine to others.",
        &[
            "On a Mac, turn on System Settings > General > Sharing > Remote Login.",
            "On Linux, install the OpenSSH server, then run `sudo systemctl enable --now sshd`. On Debian and Ubuntu the service is `ssh`.",
            "On Windows, add the optional feature OpenSSH Server as administrator, then start the service sshd.",
            "If the server uses another port, run `murmur ssh laptop --allow --port 2222`.",
        ],
    ),
    entry(
        "ssh.not_allowed",
        "Each machine needs your yes once before murmur opens it. The yes needs your PIN.",
        &["Run `murmur ssh laptop --allow`, with the name of that machine."],
    ),
    entry(
        "ssh.other_room",
        "SSH opens the whole machine, so each room on it that has a PIN must agree. Otherwise a program could make a room of its own and allow it there.",
        &["Choose the other room and do the same there within 10 minutes."],
    ),
    entry(
        "ssh.other_request",
        "You said yes to one command, and the machine that has to run it got another one with the same number. Nothing ran. A correct murmur never does that, so somebody may have the machine that asked.",
        &[
            "Refuse the request.",
            "If you do not know why this happened, remove the machine that asked with `murmur machines remove`.",
        ],
    ),
    entry(
        "ssh.no_pin",
        "The other machine lets you in only if you show the PIN. This room has none, so every program could pose as you.",
        &["Run `murmur pin set`, then try again."],
    ),
    entry(
        "ssh.managed",
        "The file ~/.ssh/authorized_keys there is a link, is read-only, or has a second name. Another program, such as Nix or a dotfiles tool, looks after it, so murmur leaves it alone.",
        &[
            "Add a key of your own with that program.",
            "`murmur ssh` then uses your own setup.",
        ],
    ),
    entry(
        "ssh.keys_elsewhere",
        "The settings of the SSH server there name another file for the keys, so a line of murmur would do nothing.",
        &["Add a key of your own where that server reads it. `murmur ssh` then uses it."],
    ),
    entry(
        "ssh.keys_off",
        "The SSH server there accepts no keys at all.",
        &[
            "Allow keys in the settings of the server.",
            "`murmur ssh` also works if you have another way in that asks nothing.",
        ],
    ),
    entry(
        "ssh.administrator",
        "On Windows, the keys of all administrators are in one file that only they can change. murmur does not touch it.",
        &[
            "Add a key of your own to administrators_authorized_keys in C:\\ProgramData\\ssh.",
            "Or run murmur there as a standard user.",
        ],
    ),
    entry(
        "ssh.not_in_group",
        "Remote Login on that Mac lets only some users in, and yours is not in the list.",
        &["Add the user in System Settings > General > Sharing > Remote Login."],
    ),
    entry(
        "ssh.no_host_key",
        "murmur asks the other machine how to recognise its SSH server, and got no answer. It does not connect without that.",
        &["Restart the SSH server there, then try again."],
    ),
    entry(
        "ssh.bad_key",
        "The other machine takes only a key that murmur made for one connection.",
        &["Update murmur on both machines."],
    ),
    entry(
        "ssh.busy",
        "The other machine lets in a few connections and runs a few commands at a time. It can also be that a command was allowed twice.",
        &["Wait a minute, then try again."],
    ),
    entry(
        "ssh.command",
        "You must see all of a command before you allow it. So murmur refuses one that is empty or too long, or that has characters that nobody can see. The folder must exist there.",
        &["Write the command in plain characters. Put a long one in a file there first."],
    ),
    entry(
        "ssh.other_user",
        "You allowed a command for one user, and murmur runs there as another one now.",
        &["Ask for the command again."],
    ),
    entry(
        "ssh.gone",
        "The other machine keeps a result for one hour, and only until murmur restarts there. It can also be that your yes did not arrive in time. The command did not run then.",
        &["Look at that machine if the command did its work. Then ask for it again."],
    ),
    entry(
        "ssh.no_client",
        "murmur starts the `ssh` program of the system, and this machine has none.",
        &[
            "On Linux, install the OpenSSH client.",
            "On Windows, add the optional feature OpenSSH Client.",
        ],
    ),
    entry(
        "ssh.refused",
        "The SSH server answered, and did not let you in. Settings such as AllowUsers can be why, or a home folder that others can write to.",
        &["Look at the log of the SSH server on that machine."],
    ),
    entry(
        "ssh.closed",
        "The SSH server runs there, but this machine cannot reach its port. A firewall can stop it, or the server listens on another address. New servers also refuse a machine for a while after several logins that failed.",
        &[
            "Allow the port in the firewall of that machine.",
            "If it worked before, wait a minute. Then use `murmur ssh laptop --fresh`, which does not try your own keys first.",
        ],
    ),
    entry(
        "ssh.failed",
        "Something else went wrong. The error has all that is known.",
        &["Try again. If it repeats, run `murmur doctor` on both machines."],
    ),
    entry(
        "ssh.no_terminal",
        "murmur can show a terminal in the page for machines with Linux and macOS. Windows has no way to do this that murmur can use.",
        &["Run `murmur ssh laptop` in a terminal on another computer."],
    ),
    entry(
        "ssh.not_the_page",
        "A terminal in the page is for you alone. So murmur refuses all other programs, and agents too.",
        &["Run `murmur ssh laptop` yourself."],
    ),
    entry(
        "ssh.terminals_full",
        "Each machine shows at most two terminals in the page at one time.",
        &["Close one of them. If the page is gone, wait a minute. Then it closes by itself."],
    ),
    entry(
        "ssh.terminal_gone",
        "The terminal is closed. Its shell ended, or the page was away for more than a minute, or murmur restarted there. A terminal also closes after eight hours.",
        &["Open a new one. For work that must go on, start `tmux` or `screen` in it."],
    ),
    entry(
        "ssh.terminal_locked",
        "Nobody typed in the terminal for ten minutes, so it wants the PIN again. The program in it goes on.",
        &["Type the PIN in the page."],
    ),
];
