//! Logging in, and the one password of murmur.

use super::{Explanation, entry, network::NEW_PASSWORD};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "login.agent",
        "Only you can do this. The command came from a Claude, from something that a Claude started, or from a terminal where a Claude runs. A login never counts there.",
        &[
            "Do it in the window of `murmur ui`, on the page, or in another terminal.",
            "What you type after `/murmur` in Claude Code waits for your yes, if a login is enough for it. What needs your password or a PIN each time does not work there.",
            "An agent can ask you for some changes instead. They wait for your yes too.",
        ],
    ),
    entry(
        "typed.full",
        "More than 5 commands that were typed in Claude Code on this machine wait for you, or there were more than 20 in an hour. An agent can type them too, so there is a limit.",
        &[
            "Answer those that wait: `murmur requests` shows them.",
            "Run the command in a terminal instead.",
        ],
    ),
    entry(
        "typed.over",
        "A command that was typed in Claude Code waits for your yes for one hour. This one is older, so it does not run any more.",
        &["Type it again, or run it in a terminal."],
    ),
    entry(
        "login.already_there",
        "The two machines are yours already and have the same password.",
        &["Run `murmur join` to see the rooms of your other machines."],
    ),
    entry(
        "login.needed",
        "murmur wants to know that you sit here. You log in once in each terminal and window, after the computer starts. Reading needs no login.",
        &[
            "Run `murmur login` in this terminal.",
            "For a script, add `--password-stdin` to the command and pipe the password in. It then counts for this command only.",
            "On Windows, and where murmur cannot see which terminal a command is in, each command asks. The window asks once.",
        ],
    ),
    entry(
        "login.nobody_there",
        "murmur found no machine of yours to log in through. Perhaps murmur is older there, or has no password yet.",
        &[
            "Run `murmur status` on the other machine. Update murmur there if it is older than here.",
            "If both work, run `murmur login --through` with the tailnet address of the other machine.",
            "If this is your first machine, run `murmur setup`.",
        ],
    ),
    entry(
        "login.not_in_room",
        "The other machine left the room, or somebody removed it there. So it cannot let this machine in.",
        &["Run `murmur join` to see which rooms are there now."],
    ),
    entry(
        "login.other_password",
        "Two of your machines chose their murmur passwords before they knew of each other. murmur cannot tell that both are yours.",
        &[
            "On one of them, run `murmur login --through` with the address of the other one. Type the password of this machine first, and then the one of the other machine. After that, both have the password of the other one.",
            NEW_PASSWORD,
        ],
    ),
    entry(
        "login.password",
        "This change could lock you out or let somebody in. So it needs your password each time, also if you are logged in.",
        &["Type your murmur password when murmur asks.", NEW_PASSWORD],
    ),
    entry(
        "password.already_waits",
        "Several new passwords wait for their 24 hours. murmur takes no more, so that a program cannot begin them without end.",
        &["Run `murmur password stop`. Then run `murmur password forgot` again."],
    ),
    entry(
        "password.behind",
        "Your password changed while a machine was off. That machine only believes a new password if the one of before shows that you made it.",
        &[
            "On that machine, run `murmur login` and type the password from before the change. After that, it knows the new one.",
            "If you forgot that one, run `murmur password forgot` there.",
        ],
    ),
    entry(
        "password.guessed",
        "A machine of yours got 10 wrong passwords or invitations within a day. Each further one has to wait longer, up to 15 minutes, also after a restart.",
        &[
            "If the address is a machine of yours, somebody typed the wrong password there. Then there is nothing to do.",
            "If you do not know the address, take that computer off your network.",
            "If your password is short or used elsewhere, run `murmur password` to change it.",
        ],
    ),
    entry(
        "password.common",
        "Many people use this password, or it is made of the name of a room, a machine or yours. Somebody would try it first.",
        &["Use several unrelated words."],
    ),
    entry(
        "password.none",
        "This murmur has no password yet. That is so if you were only invited to the rooms of others.",
        &[
            "Run `murmur password` to choose one.",
            "If you use murmur on another machine already, run `murmur login` instead.",
        ],
    ),
    entry(
        "password.of_room",
        "Until murmur 0.6 each room had its own password. Now one password counts for all of murmur, and it is the one of another room.",
        &[
            "Type the password of the room that murmur names.",
            NEW_PASSWORD,
        ],
    ),
    entry(
        "password.old_needed",
        "Whoever changes the password, or brings the one of other machines here, must know the one of now. Otherwise a program could take murmur from you.",
        &[
            "Run `murmur password`, or `murmur login --through` again. Type the password of this machine first.",
            NEW_PASSWORD,
        ],
    ),
];
