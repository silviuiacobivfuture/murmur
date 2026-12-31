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
        "ssh.paused",
        "The PIN of the room is not the one that you had when you allowed SSH there. Somebody with one of your machines could have changed it.",
        &[
            "Run `murmur ssh laptop --allow` and give the old PIN as well.",
            "If you do not know the old PIN, run the same command on that machine itself.",
            "If you did not change the PIN, remove the machine that you lost with `murmur machines remove`.",
        ],
    ),
    entry(
        "ssh.no_pin",
        "The other machine lets you in only if you show the PIN. This room has none, so every program could pose as you.",
        &["Run `murmur pin set`, then try again."],
    ),
    entry(
        "ssh.wrong_pin",
        "The other machine checked the PIN itself, and it was wrong.",
        &["Try again with the PIN of this room."],
    ),
    entry(
        "ssh.pin_wait",
        "The other machine got too many wrong PINs, so it takes none for a while.",
        &[
            "Wait, then try again.",
            "If you did not type wrong PINs, look for a program or a lost machine that did.",
        ],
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
];
