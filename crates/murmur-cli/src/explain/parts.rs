//! Servers, plugins and rules of the Claude Code of an agent.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "parts.exists",
        "Each place has only one server of a name. There is one with this name already.",
        &[
            "Change the server that is there.",
            "Or choose another name.",
        ],
    ),
    entry(
        "parts.failed",
        "murmur gave the change to Claude Code on that machine. Claude Code did not make it, and said why.",
        &["Correct what it says.", "Then make the change again."],
    ),
    entry(
        "parts.inside",
        "murmur was started on that machine from inside a Claude. Claude Code takes no MCP server there, because its own question would not show it. Nothing changed.",
        &[
            "Open a terminal on that machine, outside of Claude Code.",
            "Run `murmur service restart`.",
            "Then save the server again.",
        ],
    ),
    entry(
        "parts.key_in_project",
        "Everybody who has the project gets its files. A key in one of them would go to all of them.",
        &[
            "Choose \"This folder\" or \"All folders\" as the place.",
            "Or write a variable of that machine, such as ${SHOP_KEY}.",
        ],
    ),
    entry(
        "parts.lost",
        "murmur took the old server out to put the new one in. Claude Code refused the new one, and then also the old one.",
        &[
            "Add the server again, with its keys.",
            "If it repeats, add it with `claude mcp add` on that machine.",
        ],
    ),
    entry(
        "parts.market",
        "A marketplace is a list of plugins. Claude Code finds it on GitHub or at a secure address.",
        &["Write it as `owner/name`, or as an address that starts with https://."],
    ),
    entry(
        "parts.missing",
        "The server, plugin or rule is not there any more. Somebody can have removed it in the meantime.",
        &["Open the list again.", "Look for the name that it has now."],
    ),
    entry(
        "parts.murmurs",
        "The agent is in murmur only through this plugin. Without it, the agent gets no messages.",
        &["If you do not want the agent in the room, remove it there."],
    ),
    entry(
        "parts.name",
        "The name of a server has up to 64 letters, digits, - and _. Claude Code keeps some names for itself.",
        &["Choose another name, such as shop-db."],
    ),
    entry(
        "parts.not_yours",
        "A plugin, your account or your organization brought it. Or it has parts that murmur does not know.",
        &[
            "Turn it off here.",
            "Or change it at the place where it comes from.",
        ],
    ),
    entry(
        "parts.old",
        "murmur saves an MCP server through Claude Code. It gives the keys through the input, so that no other program sees them. Claude Code can read them there from 2.1.327 on.",
        &[
            "Run `claude update` on that machine. With Homebrew or WinGet, upgrade it there.",
            "Then save the server again.",
        ],
    ),
    entry(
        "parts.outdated",
        "Somebody changed the file after you opened it. murmur did not write over that change.",
        &["Open the file again.", "Put your change into the new text."],
    ),
    entry(
        "parts.pasted",
        "murmur reads one `claude mcp add` line, or the JSON of one server. The text is not one of them.",
        &[
            "Copy the whole line or the whole JSON.",
            "Or fill in the form.",
        ],
    ),
    entry(
        "parts.password",
        "Something new can run on that machine after the change. The PIN alone does not allow that.",
        &[
            "Enter the murmur password as well.",
            "If nobody knows it, run `murmur password forgot`.",
        ],
    ),
    entry(
        "parts.plugin",
        "A plugin has a name and a marketplace, with an @ between them.",
        &["Write it as NAME@MARKETPLACE, such as tools@shop."],
    ),
    entry(
        "parts.rule",
        "A rule is the name of a tool, with a part in brackets or without it.",
        &["Write it such as Bash(npm test:*) or WebFetch."],
    ),
    entry(
        "parts.secret",
        "The value is the name of a secret, and this version of murmur has no store for secrets.",
        &["Type the key itself. murmur never shows it again."],
    ),
    entry(
        "parts.server",
        "A part of the server is missing or wrong, so Claude Code could not start it.",
        &["Correct the part that the error names.", "Then try again."],
    ),
    entry(
        "parts.too_large",
        "murmur shows and writes such a file only up to 256 kilobytes.",
        &[
            "Make the text shorter.",
            "Or change the file on that machine.",
        ],
    ),
    entry(
        "parts.unreadable",
        "The file is not JSON that murmur can read. A change could break it, so murmur does not write it.",
        &[
            "Open the file on that machine.",
            "Correct it, then try again.",
        ],
    ),
    entry(
        "parts.unwritable",
        "The system did not let murmur write the file. The error has the reason.",
        &[
            "Look who can write to the file on that machine.",
            "Correct that, then try again.",
        ],
    ),
];
