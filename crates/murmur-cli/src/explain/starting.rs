//! What stops the start of an agent, or what to know meanwhile.

use super::{Explanation, entry};

pub const ENTRIES: &[Explanation] = &[
    entry(
        "start.away",
        "A start goes to the other machine at once. It does not wait until that machine is back.",
        &[
            "Switch the machine on. Look at it with `murmur machines`.",
            "Choose another machine.",
        ],
    ),
    entry(
        "start.browse",
        "murmur shows folders only in the home folder. It leaves out hidden folders, and links that lead out of it.",
        &["Type the full path of the folder with `--folder`."],
    ),
    entry(
        "start.closed",
        "Somebody closed the window, or Claude Code ended by itself before the agent joined.",
        &[
            "Start it again. Read what the window says.",
            "Run `claude` in that folder to see if it works there.",
        ],
    ),
    entry(
        "start.create",
        "murmur makes one new folder in a folder that is there. The system refused this, or the folder around it is missing.",
        &[
            "Choose a folder whose parent is there.",
            "Check that you may write to it.",
        ],
    ),
    entry(
        "start.folder",
        "An agent can start only in murmur's own folder, where agents of the room worked before, or in folders that you allowed.",
        &[
            "Run `murmur agents folders` to see folders. Add `--on` for another machine.",
            "To allow a folder, run `murmur agents allow-start on --folder <folder>`.",
        ],
    ),
    entry(
        "start.in_background",
        "No window could open, so the agent runs without one. It works as well. What it asks shows in murmur.",
        &[
            "There is nothing to do.",
            "To see it, log in at that machine. Then run `murmur agents window <agent@machine>`.",
        ],
    ),
    entry(
        "start.limit",
        "A machine starts 4 agents at a time, so that a mistake cannot start very many.",
        &["Wait until one of them joined. `murmur agents` shows them."],
    ),
    entry(
        "start.locked",
        "The screen of that machine is locked. The window opened behind the lock, and Claude runs in it.",
        &[
            "There is nothing to do, unless the agent does not join.",
            "In that case, unlock the screen. Read what the window asks.",
        ],
    ),
    entry(
        "start.login",
        "Claude Code on that machine has no login. It asks for one in the window.",
        &["Go to that machine. Log in in the window."],
    ),
    entry(
        "start.model",
        "The name of a model has letters, digits and a few signs. murmur gives it to Claude Code as it is.",
        &["Leave out `--model`, or use a name such as opus."],
    ),
    entry(
        "start.no_background",
        "Without a window, a Claude must live on when murmur restarts, and find its login. This is proven only on Linux with systemd.",
        &["Leave out `--no-window`."],
    ),
    entry(
        "start.no_desktop",
        "A window needs somebody who is logged in at the desktop. It also needs `murmur desktop`, which starts when you log in.",
        &[
            "Log in at the desktop of that machine.",
            "Run `murmur doctor` there to see if everything runs.",
            "On Linux with systemd, add `--no-window`.",
        ],
    ),
    entry(
        "start.no_terminal",
        "murmur looked for your setting, for $TERMINAL and for the usual terminals. It found none.",
        &[
            "Install a terminal there.",
            "If you have one, run `murmur config set terminal <program>` on that machine.",
        ],
    ),
    entry(
        "start.not_allowed",
        "A machine starts agents for your other machines only after you allowed it for that machine.",
        &[
            "Run `murmur agents allow-start on --on <machine>` on any of your machines.",
            "Type the PIN of the room. Then start the agent again.",
        ],
    ),
    entry(
        "start.not_started",
        "murmur knows how to end only a Claude that it started.",
        &[
            "Close it in its own terminal.",
            "Start the next one with `murmur agents start`.",
        ],
    ),
    entry(
        "start.not_yours",
        "Only the owner of a machine can start programs on it.",
        &["Run `murmur agents start --on <machine>`. This asks the owner."],
    ),
    entry(
        "start.offline",
        "There is no Claude to stop or to show.",
        &["Run `murmur agents resume <agent@machine>`."],
    ),
    entry(
        "start.online",
        "A conversation of Claude Code must not be open twice, or the two would go separate ways.",
        &[
            "Use the agent where it runs.",
            "To start it anew, run `murmur agents stop` first.",
        ],
    ),
    entry(
        "start.over",
        "A window can take its start only once. After a restart of murmur, no start is left.",
        &["Close the window. Start the agent again."],
    ),
    entry(
        "start.trust",
        "Claude Code asks once for each folder if you trust it. murmur never answers this for you.",
        &[
            "Go to that machine. Accept the folder in the window.",
            "For later starts, choose a folder where Claude Code already worked.",
        ],
    ),
    entry(
        "start.unsupported",
        "murmur does not know where its own program is, so a new Claude could not reach it.",
        &[
            "Install murmur again on that machine.",
            "Run `murmur claude` there yourself. Type /murmur in it.",
        ],
    ),
    entry(
        "start.window",
        "The terminal ended at once, or murmur did not run in it.",
        &[
            "Open that terminal by hand to see if it works.",
            "Choose another one with `murmur config set terminal <program>`.",
        ],
    ),
    entry(
        "start.window_silent",
        "The window opened and Claude Code ran, but no agent joined in 10 minutes. Often it waits for an answer there.",
        &[
            "Go to that window. Answer what Claude Code asks.",
            "Type /murmur in it. Then it is an agent.",
        ],
    ),
    entry(
        "start.wish_limit",
        "Each machine can have 3 requests that wait, so that nobody can flood you.",
        &["Wait until the owner of the machine answers."],
    ),
    entry(
        "start.wish_unknown",
        "A request for an agent waits for one day. It also ends with an answer, and when murmur restarts.",
        &["Ask the other person to send it again."],
    ),
];
