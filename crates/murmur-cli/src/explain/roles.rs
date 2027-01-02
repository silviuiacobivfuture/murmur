//! Roles, the start of a lead, dialogs, and the work of agents.

use super::{Explanation, entry};

pub const ENTRIES: &[Explanation] = &[
    entry(
        "dialog.closed",
        "Somebody answered in the terminal or on another screen, or Claude went on without an answer.",
        &["There is nothing to do. The history shows how it ended."],
    ),
    entry(
        "dialog.expired",
        "A lead asked whether it may use a tool, and had no answer for 10 minutes.",
        &["Tell it to try again. Then answer in murmur."],
    ),
    entry(
        "dialog.invalid",
        "The answer left out a question, or chose something that is not offered.",
        &["Answer every question. Then send it again."],
    ),
    entry(
        "dialog.too_large",
        "Claude Code asked something with more text than murmur shows elsewhere.",
        &["Answer it in the terminal where that Claude runs."],
    ),
    entry(
        "lead.no_tasks",
        "The lead plans the work and holds no task, so that another agent can lead at any moment.",
        &[
            "Give the task to an agent with the role worker.",
            "If the lead is the only agent of the room, it can also work.",
        ],
    ),
    entry(
        "lead.not_leading",
        "Only an agent that leads, or that led before, writes notes for the next lead.",
        &["Send what you know to the lead instead."],
    ),
    entry(
        "lead.away",
        "Nobody leads this room now. murmur gives the lead to a free agent after three minutes, or starts a new one. If it cannot do that, it says what is missing.",
        &[
            "Run `murmur lead`. It says what is missing.",
            "Do what it says. Then murmur gives the room a lead by itself.",
        ],
    ),
    entry(
        "lead.stays",
        "A room always has one lead. So nobody removes it, and it does not go to another room.",
        &[
            "There is nothing to do.",
            "If this Claude is not to run any more, close it. Then murmur chooses another lead.",
            "After that you can remove this agent.",
        ],
    ),
    entry(
        "lead.always",
        "Nobody chooses, starts, moves or removes a lead. murmur chooses it and its machine by itself. This program is older than murmur, or an agent asked for it.",
        &[
            "Run `murmur lead`. It shows who leads, and why.",
            "If this was an older program, update it with `murmur update`.",
        ],
    ),
    entry(
        "page.away",
        "The machine that you chose for the page is off, asleep, or not on the network.",
        &[
            "Switch it on. Then check with `murmur status` that it is connected.",
            "Or choose another machine.",
        ],
    ),
    entry(
        "page.elsewhere",
        "One of your machines serves the page, and the others lead there. This one does not serve it now.",
        &[
            "Load the page again. It opens on the right machine. `murmur web` shows which one that is.",
        ],
    ),
    entry(
        "page.last_one",
        "One of your machines must be able to serve the page. This was the last one that may.",
        &[
            "Let another machine serve it first: `murmur web never <machine> --off`.",
            "Or turn the page off with `murmur web disable`.",
        ],
    ),
    entry(
        "page.no_password",
        "The page asks for the password of murmur, and there is none yet on this machine.",
        &["Run `murmur password` on the computer. Then sign in on the page."],
    ),
    entry(
        "page.pause",
        "There were several wrong passwords from this device. Each one makes the pause longer, on all of your machines together.",
        &[
            "Wait for the time shown. Then type the password again.",
            "If you forgot the password, run `murmur password` on one of your machines.",
        ],
    ),
    entry(
        "page.unable",
        "The machine that you chose cannot start the page, for example because another program uses its port.",
        &[
            "Run `murmur fix` on that machine.",
            "Or choose another machine.",
        ],
    ),
    entry(
        "phone.removed",
        "Somebody removed this phone, on this or another of your machines. That cannot be undone.",
        &["Open the page on it again. Then type the password of murmur."],
    ),
    entry(
        "request.ended",
        "Somebody answered this request already, or it ended by itself.",
        &["Run `murmur requests` to see what is still open."],
    ),
    entry(
        "role.gone",
        "Before murmur 0.9, one machine had the page, and you moved it with a request. Now each of your machines answers for the page, and one of them serves it. An open request from before is closed. Nothing else changed.",
        &[
            "Run `murmur web` to see which machine serves the page.",
            "Run `murmur web move <machine>` to choose another one. It needs no second yes.",
        ],
    ),
    entry(
        "role.outdated",
        "The other machine has a version of murmur that is too old for this.",
        &["Run `murmur update --everywhere`. Then try again."],
    ),
    entry(
        "role.receiver_away",
        "The machine where the lead should start cannot be reached.",
        &[
            "Switch it on. Then check with `murmur status` that it is connected.",
            "Choose another machine.",
        ],
    ),
    entry(
        "start.claude_missing",
        "The machine has no `claude` that murmur can start.",
        &[
            "Install Claude Code there.",
            "Make sure that `claude --version` works in a new terminal.",
        ],
    ),
    entry(
        "start.failed",
        "murmur ran `claude --bg` on the machine, and it ended with an error.",
        &[
            "Run `claude` in a terminal on that machine. Read what it says.",
            "Update Claude Code there: starting in the background needs a recent version.",
        ],
    ),
    entry(
        "start.not_logged_in",
        "Claude Code on the machine has no login, so a new instance cannot work.",
        &["Run `claude` in a terminal on that machine. Log in there."],
    ),
    entry(
        "start.other_pin",
        "Whether other machines may start a Claude here applies to this whole machine. So each room on it that has a PIN must agree. Otherwise a program could make a room of its own and allow it there.",
        &["Choose the other room and do the same there within 10 minutes."],
    ),
    entry(
        "start.outdated",
        "Another lead was chosen in the meantime, so no new one was started.",
        &["Look at `murmur status` to see who leads."],
    ),
    entry(
        "start.pin_needed",
        "The new lead asks you in murmur before it uses a tool. Without a PIN, any program on your machines could answer for you.",
        &["Run `murmur pin set` in a terminal. Then start it again."],
    ),
    entry(
        "start.plugin_missing",
        "Claude Code is installed on the machine, but without the murmur plugin.",
        &["Run `murmur setup` on that machine."],
    ),
    entry(
        "start.running",
        "The machine starts this one at this moment.",
        &["Wait until it joined or stopped. `murmur status` shows it."],
    ),
    entry(
        "start.silent",
        "A Claude was started but did not join the room in time.",
        &[
            "Try again.",
            "Run `murmur claude` in a terminal on that machine to see what it says.",
        ],
    ),
    entry(
        "start.untrusted",
        "Claude Code asks once whether you trust a folder, and murmur never answers that for you.",
        &[
            "Run `claude` in that folder on that machine. Accept the folder there.",
            "Choose a folder where Claude Code already worked.",
        ],
    ),
    entry(
        "work.away",
        "The transcript is on the machine where the agent runs, and that one is not connected.",
        &["Switch it on. Then check with `murmur status` that it is connected."],
    ),
    entry(
        "work.busy",
        "The machine of the agent already answers as many readers as it can.",
        &["Close other windows that show an agent. Then try again."],
    ),
    entry(
        "work.missing",
        "murmur reads what an agent did from the transcript of Claude Code, and found none.",
        &[
            "Give the agent something to do. Then look again.",
            "If it was enabled before an update of murmur, start it again.",
        ],
    ),
    entry(
        "work.outdated",
        "The machine of the agent has a version of murmur that cannot show this.",
        &["Run `murmur update --everywhere`. Then try again."],
    ),
    entry(
        "work.pin_needed",
        "The work of an agent can hold secrets, so other machines may read it only in a room with a PIN.",
        &[
            "Run `murmur pin set`. Then try again.",
            "Without a PIN, look at it on the machine where the agent runs.",
        ],
    ),
];
