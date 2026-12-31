//! Claude Code, the desktop, the window and the web page.

use super::{Explanation, entry};

const AGAIN: &str = "Try again.";
const DOCTOR: &str = "Run `murmur doctor`.";
const NEW_CODE: &str = "Run `murmur web pair` on a computer and scan the new code.";

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "claude.failed",
        "The `claude` command reported an error.",
        &["Run `claude doctor`.", AGAIN],
    ),
    entry(
        "claude.missing",
        "The `claude` command was not found. Without Claude Code this machine has no agents, but clips, files and messages to other machines work.",
        &["Run `murmur doctor` for the install command for this system."],
    ),
    entry(
        "claude.no_plugin",
        "Claude Code is installed on this machine, but does not know /murmur, so no agent can join from here.",
        &[
            "Run `murmur plugin install`.",
            "Close Claude Code, start it again with `claude`, and type /murmur in it.",
        ],
    ),
    entry(
        "claude.plugin_failed",
        "murmur could not add itself to Claude Code.",
        &[
            "Run `murmur plugin install`, which says why.",
            "Run `claude doctor`.",
        ],
    ),
    entry(
        "claude.no_instance",
        "The command must run inside a Claude Code session, because it acts for that session.",
        &["Run it from Claude Code, or use the murmur command that is meant for people."],
    ),
    entry(
        "claude.outdated",
        "This version of Claude Code does not tell murmur when you rename a session, so the agent keeps its old name.",
        &["Run `claude update`. With Homebrew or WinGet, upgrade it there."],
    ),
    entry(
        "claude.unreadable",
        "`claude --version` did not print a version murmur can read.",
        &["Run `claude doctor`."],
    ),
    entry(
        "clipboard.io",
        "A copied image or file could not be written or read on this machine.",
        &[
            "Check the free space and permissions of your home folder.",
            AGAIN,
        ],
    ),
    entry(
        "clipboard.nothing_shared",
        "Nothing has been copied to your machines yet, so there is nothing to paste.",
        &["Copy something and run `murmur copy`, or press its hotkey, on any of your machines."],
    ),
    entry(
        "clipboard.secret",
        "A password manager marked what you copied as secret. Shared clips stay in the history of all your machines, so murmur does not share secrets by itself.",
        &["To share it anyway, run `murmur copy --secret`."],
    ),
    entry(
        "route.empty",
        "There was no message to find somebody for.",
        &["Write something, or attach a file."],
    ),
    entry(
        "route.nobody",
        "murmur looks for an agent of yours in every room of this machine. There is none, or all of them block messages.",
        &[
            "Type `/murmur` in a Claude Code session to add it.",
            "`murmur agents` shows the agents and what they let through.",
        ],
    ),
    entry(
        "route.no_claude",
        "A small Claude on this machine reads a message without an address and names the agent for it. This murmur has none to ask.",
        &["Choose the agent yourself, for example with `murmur send api@laptop \"...\"`."],
    ),
    entry(
        "route.failed",
        "murmur asked Claude Code on this machine who gets the message, and got no answer it could use. Nothing was sent. The error has what Claude Code said.",
        &[
            "Choose the agent yourself this time.",
            "Run `claude` in a terminal on that machine. It says if you have to log in.",
            "Run `claude update` if your Claude Code is old.",
        ],
    ),
    entry(
        "config.file",
        "This machine's settings file could not be read or written.",
        &["Check its permissions, or delete it to return to the defaults."],
    ),
    entry(
        "config.value",
        "The setting exists, but not with this value.",
        &["Use one of the values that the error names."],
    ),
    entry(
        "desktop.lock",
        "The part that shows notifications uses a file to make sure that it runs only once, and could not open it.",
        &["Check the free space and the permissions of the folder named in the error."],
    ),
    entry(
        "plugin.files",
        "The files that connect Claude Code to murmur could not be written.",
        &["Check the permissions of the folder named in the error."],
    ),
    entry(
        "skill.option",
        "/murmur was given an option it does not know.",
        &["Run /murmur without options."],
    ),
    entry(
        "skill.misspelled",
        "One unknown word after /murmur becomes the name of this Claude instance. This one looks like a misspelled command.",
        &[
            "Type the command again.",
            "If it is the name you want, use `/murmur on <name>`.",
        ],
    ),
    entry(
        "skill.not_typed",
        "murmur's Claude Code command ran, but you did not type it. Agents cannot use it for you.",
        &[
            "Type the command yourself, such as /murmur approvals.",
            "If it repeats, run `murmur plugin install` and start a new Claude session.",
        ],
    ),
    entry(
        "skill.terminal",
        "This command asks questions, handles a password or PIN, or keeps running.",
        &["Run it in a terminal instead."],
    ),
    entry(
        "mcp.connection",
        "The connection between Claude Code and murmur failed.",
        &["Restart the Claude Code session.", DOCTOR],
    ),
    entry(
        "tool.arguments",
        "A murmur tool was called with missing or wrong values.",
        &["Correct the values named in the error."],
    ),
    entry(
        "tool.unknown",
        "murmur has no tool with that name. Claude Code may have an old list.",
        &["Restart the Claude Code session."],
    ),
    entry(
        "clipboard.empty",
        "Nothing has been copied yet.",
        &["Copy something, then try again."],
    ),
    entry(
        "clipboard.failed",
        "The system's clipboard could not be used.",
        &[AGAIN, DOCTOR],
    ),
    entry(
        "clipboard.timeout",
        "The program that holds the clipboard did not answer. It may be busy or frozen.",
        &["Copy it again, then retry."],
    ),
    entry(
        "clipboard.too_large",
        "The clipboard holds more than murmur reads from it.",
        &["Save it to a file, then run `murmur clip copy --file <path>`."],
    ),
    entry(
        "clipboard.unsupported",
        "murmur sends text, images and files. The clipboard holds something else.",
        &["Copy it in another form, or save it to a file and send that."],
    ),
    entry(
        "desktop.file",
        "A desktop settings file could not be read or written.",
        &["Check the permissions of the file named in the error."],
    ),
    entry(
        "desktop.no_display",
        "The window, the clipboard and the hotkeys need a desktop on this machine. A server or a remote shell has none.",
        &[
            "On a machine with a screen, run the command in a terminal of its desktop.",
            "On a server, use the other murmur commands. `murmur web enable` offers the same as the window to your other devices.",
            "If the daemon started before the desktop, run `murmur service restart` there.",
        ],
    ),
    entry(
        "hotkey.failed",
        "The system or your desktop did not accept the hotkey, or you did not allow it when it asked.",
        &[
            "Run `murmur hotkeys install` again, and allow the keys if your desktop asks.",
            "If it fails again, choose other keys, such as `murmur hotkeys install --copy Super+Alt+C`.",
        ],
    ),
    entry(
        "hotkey.invalid",
        "A hotkey has modifiers and one key, such as Ctrl+Alt+Shift+C.",
        &["Correct the combination."],
    ),
    entry(
        "hotkey.taken",
        "Another program already uses this combination.",
        &["Choose another one, or free this one in that program."],
    ),
    entry(
        "i3.no_config",
        "i3 has no configuration file that murmur could add its hotkeys to.",
        &["Run `i3-config-wizard`, then try again."],
    ),
    entry(
        "i3.not_ours",
        "murmur wanted to write a file, but one that it did not write is already there. It never replaces those.",
        &["Move or rename that file, then try again."],
    ),
    entry(
        "i3.unsafe_command",
        "The path of the murmur program has characters that i3 or the shell would interpret.",
        &["Install murmur in a folder with a plain name."],
    ),
    entry(
        "notify.unavailable",
        "No program shows system notifications, so approvals raise no alert.",
        &[
            "Install a notification service such as dunst. `murmur doctor` shows the command.",
            "Until then, `murmur approvals` lists what is waiting.",
        ],
    ),
    entry(
        "notify.unknown",
        "murmur could not find out whether a notification service is available.",
        &["If you see no alerts, install one such as dunst."],
    ),
    entry(
        "web.no_room",
        "A file from the page was refused because this computer's disk is almost full.",
        &["Free some space, then send the file again."],
    ),
    entry(
        "web.unknown_item",
        "The page asked for an older entry that was deleted meanwhile to keep within the storage limits.",
        &[
            "Look for it on another machine, which may keep more. `murmur storage` shows the limits.",
        ],
    ),
    entry(
        "web.unknown_upload",
        "Uploaded files are deleted after an hour, and when the page restarts.",
        &["Attach the file again."],
    ),
    entry(
        "window.already_open",
        "The murmur window is open, but i3 could not bring it to the front.",
        &["Close the other window, then open it again."],
    ),
    entry(
        "window.background",
        "The window could not start its background work.",
        &[AGAIN, DOCTOR],
    ),
    entry(
        "window.busy",
        "The window has more actions waiting than it can hold.",
        &["Wait a moment, then repeat the last action."],
    ),
    entry(
        "window.lock",
        "The window could not check whether another one is open.",
        &["Check that you own the folder of the murmur socket."],
    ),
    entry(
        "ui.browser",
        "Outside i3, murmur is a page in your browser, and the browser did not start.",
        &[
            "Run `murmur web pair` and open the link it shows.",
            "Or name a browser in the environment variable MURMUR_BROWSER.",
        ],
    ),
    entry(
        "ui.no_room",
        "This machine has not created or joined a room, so there are no agents to show.",
        &["Run `murmur setup`."],
    ),
    entry(
        "ui.page_off",
        "Where murmur's window cannot open, it is a page in your browser. A click on a notification opens it, but does not turn it on, because your other devices could then reach it.",
        &["Run `murmur ui` in a terminal once."],
    ),
    entry(
        "ui.reply",
        "The daemon answered with something this program does not know, usually because only one of them was updated.",
        &["Run `murmur service restart`."],
    ),
    entry(
        "window.open",
        "The window could not be opened on this display.",
        &[DOCTOR],
    ),
    entry(
        "window.preferences",
        "The window's settings could not be saved. It still works, but forgets them when it closes.",
        &["Check the permissions and free space of murmur's settings folder."],
    ),
    entry(
        "web.address_in_use",
        "Another program uses the port of the web page.",
        &["Stop that program, then run `murmur web enable`."],
    ),
    entry(
        "web.address_missing",
        "The web page listens only on this machine's tailnet address, which is missing now.",
        &["Connect Tailscale, then run `murmur web enable`."],
    ),
    entry(
        "web.bad_code",
        "Pairing codes work once and expire after a few minutes. A newer code also replaces them.",
        &[NEW_CODE],
    ),
    entry(
        "web.bad_pass",
        "A phone gets into the page of another machine with a pass, which works once and for 90 days. This one was used, is too old, or its phone was removed.",
        &[NEW_CODE],
    ),
    entry(
        "web.busy",
        "Too many connections to the web page are open.",
        &["Close other murmur tabs, then try again."],
    ),
    entry(
        "web.invalid",
        "The web page sent something murmur could not read.",
        &["Reload the page."],
    ),
    entry(
        "web.io",
        "The web page could not do its work.",
        &[AGAIN, DOCTOR],
    ),
    entry(
        "web.no_phone",
        "A phone reaches the web page only through Tailscale. This machine sees no phone in your tailnet that belongs to you.",
        &["Install Tailscale on the phone and sign in with the same user as here."],
    ),
    entry(
        "web.not_offered",
        "Setup, passwords and membership can be changed only on a computer.",
        &["Use the murmur command there."],
    ),
    entry(
        "web.not_paired",
        "This device was never paired, or its access was removed.",
        &[NEW_CODE],
    ),
    entry(
        "web.not_reached",
        "The phone is connected to the tailnet, but nothing from it has arrived at the web page since the page was turned on.",
        &[
            "Open the address shown by `murmur web` on the phone.",
            "Switch Tailscale off and on again on the phone.",
            "Log out of Tailscale on the phone and in again, with the same user and server. An old login can look connected and reach nothing.",
            "Allow the port in that address in this machine's firewall, for example with `sudo ufw allow in on tailscale0`.",
            "If your tailnet has its own access rules, let the phone reach this machine.",
        ],
    ),
    entry(
        "web.off",
        "A phone can only be paired while the web page is on.",
        &["Run `murmur web pair`, which offers to turn it on."],
    ),
    entry(
        "web.open_address",
        "The web page refuses to listen on every address, because it must be reachable only over the tailnet.",
        &["Use this machine's tailnet address."],
    ),
    entry(
        "web.phone_offline",
        "The phone belongs to your tailnet, but Tailscale is not connected on it now.",
        &[
            "Open Tailscale on the phone and connect it.",
            "Phones allow one VPN at a time. Turn off any other.",
        ],
    ),
    entry(
        "web.store",
        "The list of paired devices could not be read or saved.",
        &[DOCTOR],
    ),
    entry(
        "web.throttled",
        "There were too many failed attempts from this device.",
        &["Wait for the time shown, then scan a new code."],
    ),
    entry(
        "web.too_large",
        "The message is too long to send from the web page.",
        &["Shorten it, or send it from a computer."],
    ),
    entry(
        "web.too_many_phones",
        "No more devices can be paired.",
        &["Remove one with `murmur web revoke <device>`."],
    ),
    entry("web.too_slow", "The request took too long.", &[AGAIN]),
    entry(
        "web.unknown_phone",
        "No paired device has that name.",
        &["Run `murmur web devices` to see the names."],
    ),
    entry(
        "web.wrong_host",
        "The page was opened with an address that is not this machine's own.",
        &["Open the address shown by `murmur web`."],
    ),
    entry(
        "web.wrong_origin",
        "Another web page tried to act as murmur, and was stopped.",
        &["Open murmur's own page and try there."],
    ),
];
