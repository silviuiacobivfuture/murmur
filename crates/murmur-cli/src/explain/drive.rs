//! The model, the effort and the / commands of agents.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "drive.blocked",
        "This command opens something in the terminal, changes only the terminal, or ends the Claude. Nobody would see its question in murmur, so murmur does not run it. Nothing happened.",
        &[
            "Do what the message says in place of it.",
            "Or type the command in the terminal of the agent.",
            "`murmur agents commands AGENT@MACHINE` shows which commands run from murmur.",
        ],
    ),
    entry(
        "drive.busy",
        "An agent runs commands one after the other, when its turn is over. Ten of them wait already.",
        &[
            "Wait until some of them are done.",
            "Then run the command again.",
        ],
    ),
    entry(
        "drive.effort",
        "Claude Code knows the efforts low, medium, high, xhigh and max. With auto, the agent uses its own again.",
        &["Use one of these words, such as `/effort high`."],
    ),
    entry(
        "drive.failed",
        "Claude Code took the command and did not run it. The reason is what Claude Code said. This also happens if somebody stopped the agent before.",
        &[
            "Run the command again.",
            "If it fails again, type it in the terminal of the agent.",
        ],
    ),
    entry(
        "drive.fresh_gone",
        "An agent goes to a new conversation only if the Human asked for that in murmur. Each such order counts once.",
        &[
            "Run `murmur agents` to see if the agent is still there.",
            "Run `murmur agents clear AGENT@MACHINE` to begin again.",
        ],
    ),
    entry(
        "drive.fresh_waits",
        "You asked for a new conversation already. It begins when the turn of the agent is over.",
        &[
            "Wait until the agent is idle.",
            "To end its turn now, press Escape in the terminal of the agent.",
        ],
    ),
    entry(
        "drive.lost",
        "The connection between murmur and the Claude of the agent ended before the result came. The command ran or did not run. murmur never sends a command two times.",
        &[
            "Look in the work of the agent to see what happened.",
            "If nothing happened, run the command again.",
        ],
    ),
    entry(
        "drive.moved",
        "Somebody began or opened another conversation in the terminal of this agent. Your command was for the conversation before, so nothing ran.",
        &[
            "Look at the chat of the agent again.",
            "If you still want the command, run it again.",
        ],
    ),
    entry(
        "drive.not_there",
        "A part of murmur's plugin runs commands inside the Claude of an agent. In this Claude it does not run. Claude Code is older than 2.1.287, its hooks are off, or the plugin came after the Claude started.",
        &[
            "Run `claude update` on that machine.",
            "Restart the agent: `murmur agents restart AGENT@MACHINE`.",
            "Until then, type the command in the terminal of the agent.",
        ],
    ),
    entry(
        "drive.offline",
        "The Claude of this agent is closed. Only an open Claude can run a command.",
        &[
            "Start the agent again: `murmur agents resume AGENT@MACHINE`.",
            "Then run the command again.",
        ],
    ),
    entry(
        "drive.only_live",
        "murmur can set subagents only while the Claude of their agent runs murmur's plugin for it. In this Claude it does not run.",
        &[
            "Run `claude update` on that machine, then restart the agent.",
            "Or set CLAUDE_CODE_SUBAGENT_MODEL before you start the agent.",
        ],
    ),
    entry(
        "drive.only_there",
        "murmur changes the model or the effort inside the Claude, or with a new start. This Claude has no part of murmur's plugin for it, and murmur did not start it.",
        &[
            "Type `/model` or `/effort` in the terminal of the agent.",
            "Or close this Claude, and start it with `murmur claude --continue`.",
        ],
    ),
    entry(
        "drive.subagent_gone",
        "Only a subagent that works has a model that you can set. This one ended, or never was there.",
        &[
            "Run `murmur agents` to see the subagents that work.",
            "To set all new ones, use `murmur agents model AGENT@MACHINE MODEL --subagents`.",
        ],
    ),
    entry(
        "drive.too_long",
        "The words after a command can have 16 kilobytes.",
        &["Put the long text into a file on that machine, and name the file."],
    ),
    entry(
        "drive.unknown",
        "The Claude of this agent does not list this command. Each agent has its own skills, plugins and MCP servers.",
        &[
            "Run `murmur agents commands AGENT@MACHINE` to see what it has.",
            "If you wanted to send a message, put a space before the slash.",
        ],
    ),
    entry(
        "drive.words_needed",
        "Without words after it, this command asks for them in the terminal. Nobody would see that in murmur.",
        &["Type the words after the command, such as `/rename shop api`."],
    ),
    entry(
        "drive.working",
        "For this agent a new model or effort needs a new start. That would stop what the agent does now, so murmur does not do it.",
        &[
            "Wait until the agent is idle. Then try again.",
            "With a newer Claude Code no new start is necessary: run `claude update` there.",
        ],
    ),
];
