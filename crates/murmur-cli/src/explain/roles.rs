//! Roles, the start of an orchestrator, dialogs, and the work of agents.

use super::{Explanation, entry};

pub const ENTRIES: &[Explanation] = &[
    entry(
        "dialog.closed",
        "Somebody answered in the terminal or on another screen, or Claude went on without an answer.",
        &["Nothing has to be done. The history shows how it ended."],
    ),
    entry(
        "dialog.expired",
        "An orchestrator asked whether it may use a tool, and had no answer for 10 minutes.",
        &["Tell it to try again, and answer in murmur."],
    ),
    entry(
        "dialog.invalid",
        "The answer left out a question, or chose something that is not offered.",
        &["Answer every question, then send it again."],
    ),
    entry(
        "dialog.too_large",
        "Claude Code asked something with more text than murmur shows elsewhere.",
        &["Answer it in the terminal where that Claude runs."],
    ),
    entry(
        "main.away",
        "The main machine cannot be reached, and no other one stands in yet.",
        &[
            "Wait two minutes. Another machine then takes over by itself.",
            "If none does, run `murmur status` on another machine to see why.",
        ],
    ),
    entry(
        "main.elsewhere",
        "The page belongs to the main machine, and this is another one.",
        &[
            "Open the page at the address that `murmur status` shows.",
            "If you want the page here, run `murmur main <this machine>` and accept it.",
        ],
    ),
    entry(
        "main.not_in_session",
        "The main machine serves the page, but it is not part of this session.",
        &["Run `murmur join` on the main machine."],
    ),
    entry(
        "main.standing_in",
        "The main machine was away for two minutes, so another one serves the page.",
        &["Nothing has to be done. When the main machine is back, it asks for the role."],
    ),
    entry(
        "orchestrator.away",
        "Nobody leads this session at the moment. murmur never chooses a new orchestrator without you.",
        &[
            "Choose another agent with `murmur agents orchestrator <agent@machine>`.",
            "Start a new one with `murmur agents orchestrator --start <machine>`.",
            "Run `murmur agents orchestrator --wait` if you know that it comes back.",
        ],
    ),
    entry(
        "phone.removed",
        "This phone was removed, on this or another of your machines. That cannot be undone.",
        &["Run `murmur web pair` on a computer and scan the new code."],
    ),
    entry(
        "role.denied",
        "A request to move a role was refused, so everything stayed as it was.",
        &["Ask again if that was a mistake."],
    ),
    entry(
        "role.expired",
        "A request to move a role ended because it was not accepted within 10 minutes.",
        &["Ask again. Then accept it on both machines, or once on the page or phone."],
    ),
    entry(
        "role.failed",
        "You accepted, but the new machine did not take the role within a minute. The old one keeps it.",
        &[
            "Try again.",
            "Run `murmur status` on the new machine to see what is wrong there.",
        ],
    ),
    entry(
        "role.held",
        "The machine you chose has the role already.",
        &["Choose another machine, or leave it as it is."],
    ),
    entry(
        "role.holder_away",
        "The machine that has the role cannot be reached, so it cannot give the role up.",
        &[
            "Switch it on and check with `murmur status` that it is connected.",
            "If it is gone for good, wait until another machine stands in. Then move the role to that machine, and accept it on its page.",
        ],
    ),
    entry(
        "role.not_here",
        "A request to move a role is accepted on the two machines it is about.",
        &["Run `murmur requests` on each of them, or accept it once on the page or phone."],
    ),
    entry(
        "role.not_yours",
        "A role can only move between machines of the same Human.",
        &["Choose one of your own machines. `murmur status` lists them."],
    ),
    entry(
        "role.outdated",
        "The other machine has a version of murmur without roles.",
        &["Run `murmur update --everywhere`, then try again."],
    ),
    entry(
        "role.page_only",
        "The machine that has the role is away, so nobody can confirm that you want to move it. A program could answer in a terminal or window, so only an answer on the page counts.",
        &[
            "Open the page of the machine that stands in, on your phone or with `murmur ui --page` there, and accept it.",
            "Or wait until the other machine is back, and ask again.",
        ],
    ),
    entry(
        "role.receiver_away",
        "The machine that should get the role cannot be reached.",
        &[
            "Switch it on and check with `murmur status` that it is connected.",
            "Choose another machine.",
        ],
    ),
    entry(
        "role.taken",
        "Another of your machines gave away a role that this one has, and you did not accept that here. This machine took it back.",
        &[
            "If you did this while the two were not connected, ask for the role again.",
            "If you did not, somebody else may control that machine. Remove it with `murmur machines remove <machine>`.",
        ],
    ),
    entry(
        "role.unable",
        "The machine that should become the main one cannot serve the page.",
        &[
            "Run `murmur status` on that machine to see why its page does not start.",
            "Choose another machine.",
        ],
    ),
    entry(
        "role.unknown",
        "The request to move a role that you answered has ended already.",
        &[
            "Look at `murmur status` to see who has the role now.",
            "Ask again if it still has to move.",
        ],
    ),
    entry(
        "role.waiting",
        "A request to move this role is still open, and there can be only one.",
        &[
            "Look at it with `murmur requests`, then accept or refuse it.",
            "It ends by itself after 10 minutes.",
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
            "Run `claude` in a terminal on that machine and see what it says.",
            "Update Claude Code there: starting in the background needs a recent version.",
        ],
    ),
    entry(
        "start.folder",
        "A new orchestrator can start only in a folder where an agent of this session worked before, or in murmur's own.",
        &["Choose another folder, or none. `murmur agents allow-start` lists those that work."],
    ),
    entry(
        "start.not_allowed",
        "A machine starts a Claude for another one only after you allowed it there.",
        &[
            "Run `murmur agents allow-start on` on that machine, or allow it in the settings of murmur's window there.",
        ],
    ),
    entry(
        "start.not_logged_in",
        "Claude Code on the machine has no login, so a new instance cannot work.",
        &["Run `claude` in a terminal on that machine and log in."],
    ),
    entry(
        "start.other_pin",
        "Whether other machines may start a Claude here applies to this whole machine. So every session on it that has a PIN has to agree, or a program could make a session of its own and allow it there.",
        &["Choose the other session and do the same there within 10 minutes."],
    ),
    entry(
        "start.outdated",
        "Another orchestrator was chosen in the meantime, so no new one was started.",
        &["Look at `murmur status` to see who leads."],
    ),
    entry(
        "start.pin_needed",
        "The new orchestrator asks you in murmur before it uses a tool. Without a PIN, any program on your machines could answer for you.",
        &["Run `murmur pin set` in a terminal, then start it again."],
    ),
    entry(
        "start.plugin_missing",
        "Claude Code is installed on the machine, but without the murmur plugin.",
        &["Run `murmur setup` on that machine."],
    ),
    entry(
        "start.running",
        "The machine is starting an orchestrator at this moment.",
        &["Wait up to 90 seconds, then look at `murmur status`."],
    ),
    entry(
        "start.silent",
        "A Claude was started but did not join the session in time.",
        &[
            "Try again.",
            "Run `murmur claude` in a terminal on that machine to see what it says.",
        ],
    ),
    entry(
        "start.unsupported",
        "murmur can start a Claude in the background only on Linux with systemd. Elsewhere this is not proven yet.",
        &[
            "Choose another machine.",
            "Run `murmur claude` there yourself, then /murmur, and choose it as orchestrator.",
        ],
    ),
    entry(
        "start.untrusted",
        "Claude Code asks once whether you trust a folder, and murmur never answers that for you.",
        &[
            "Run `claude` in that folder on that machine and accept it.",
            "Choose a folder where Claude Code already worked.",
        ],
    ),
    entry(
        "work.away",
        "The transcript is on the machine where the agent runs, and that one is not connected.",
        &["Switch it on and check with `murmur status` that it is connected."],
    ),
    entry(
        "work.busy",
        "The machine of the agent already answers as many readers as it can.",
        &["Close other windows that show an agent, then try again."],
    ),
    entry(
        "work.missing",
        "murmur reads what an agent did from the transcript of Claude Code, and found none.",
        &[
            "Give the agent something to do, then look again.",
            "If it was enabled before an update of murmur, start it again.",
        ],
    ),
    entry(
        "work.outdated",
        "The machine of the agent has a version of murmur that cannot show this.",
        &["Run `murmur update --everywhere`, then try again."],
    ),
    entry(
        "work.pin_needed",
        "What an agent did can hold secrets, so other machines may read it only in a session with a PIN.",
        &[
            "Run `murmur pin set`, then try again.",
            "Without a PIN, look at it on the machine where the agent runs.",
        ],
    ),
];
