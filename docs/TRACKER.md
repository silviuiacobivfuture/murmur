# murmur tracker

Every request, with its current state. Updated in the same change as the work.

Done = built, and tested as far as possible without the user. What only needs a
look on real machines is listed at the end and holds nothing up.
In progress = being built now.
Not started = agreed, nothing built yet.
Designed = specified in `ARCHITECTURE.md`, not built. Blocked = waiting on
something named in the notes.

## Foundation

| # | Request | State | Notes |
|---|---|---|---|
| 1 | Rust, one binary, both receiver and server | Done | `crates/murmur` |
| 2 | Works with any Headscale or Tailscale server | Done | Uses only the local `tailscale` client |
| 3 | Auto-discover my machines | Done | Two real machines found each other in 3 s |
| 4 | End-to-end encryption, direct between machines | Done | Tested between the same two machines |
| 5 | Encrypted history on disk | Done | |
| 6 | Real time and highly optimised | Done | Between two real machines: message wakes an agent in 5 to 8 ms (median), files reach about 75 % of the speed of plain SSH. Files that are not being read no longer hold up messages (after 0.1.0). Disk writes are combined. A full history of 100,000 entries opens in under 1 s |
| 7 | Files up to 400 lines, enforced | Done | `scripts/check.sh` |
| 8 | Clear interfaces, concise errors, consistency | Done | One error form; `murmur explain` covers every code, enforced by a test |
| 9 | Test thoroughly for silly mistakes | In progress | Trials between two real machines and with a real Claude. After 0.1.0, a rare fault was fixed that could stop an agent from hearing new messages. A nightly half-hour run on 2026-12-25 stopped on a request that was never answered. It has not happened again in repeated runs here; the nightly run now records where the daemon stands if it does |

## Rooms, machines and agents

| # | Request | State | Notes |
|---|---|---|---|
| 10 | First machine creates a named room and password | Done | `murmur setup` |
| 11 | Other machines detect the room and join | Done | `murmur setup` or `murmur join`; joining took 0.15 s |
| 12 | Enter the password once per machine | Done | The password is never stored |
| 13 | Survive restarts, configurable autostart | Done | Tested across daemon restarts. Interrupted setup recovers, and a machine that restarts right after joining finds its way back |
| 14 | Machines and agents kept separate | Done | |
| 15 | Onboarding gaps and reconciliation | Done | Offline queues, resumed transfers, removals and relaying are tested |
| 16 | Teams: agents in several teams, across machines | Done | Command line, window and phone page |

## Claude integration

| # | Request | State | Notes |
|---|---|---|---|
| 17 | `/murmur` adds a Claude instance to the swarm | Done | Tested with a live Claude Code session, including waking it while idle |
| 18 | Hooks, skill and instructions, easy to install | Done | `murmur plugin install`, also offered by setup |
| 19 | Current MCP (2026-07-28), with older clients | Done | "MCP 2.0" is not an official name |
| 20 | CLI for agents to send messages and data | Done | |
| 21 | Binary attachments | Done | 200 MB arrived intact between two machines |
| 22 | Approval per agent and per machine, safe default | Done | `ask` by default; asking and approving tested live |

## Interfaces

| # | Request | State | Notes |
|---|---|---|---|
| 23 | Interactive CLI, with a view for every feature | Done | |
| 24 | Native i3 window, same on every machine | Done | Used on two real i3 desktops |
| 25 | Shared clipboard with history | Done | Text, images and up to 256 files at once; no folders |
| 26 | Four-key hotkeys, no conflicts, custom option | Done | i3 only so far. Used on two real desktops. After 0.1.0, setup suggests keys that nothing else uses, Moonlight included. `V` pastes the newest clip; the history is in the window (`M`) |
| 27 | System notifications | Done | Seen on a real desktop with dunst. A question says how to answer it and closes by itself after 15 s |
| 28 | Cursor badge, with fallbacks | Done | Tested against a real X server |
| 29 | Direct messages to any agent from the window | Done | Used on a real desktop. See 48 for the answers |
| 30 | Team management in the interfaces | Done | Command line, window and phone page |
| 31 | Mobile page, status first | Done | Tested in a browser. 53 replaces its layout |
| 32 | Clear guidance when stuck (`doctor`, `explain`) | Done | `doctor` and `explain` are done, and `murmur pin reset` recovers from a forgotten PIN |

## Delivery

| # | Request | State | Notes |
|---|---|---|---|
| 33 | Linux, macOS and Windows | Done | All tests pass in CI on Linux (x86_64 and arm64), macOS and Windows |
| 34 | Install with `curl` | Done | Version 0.1.0 installed from the published release on Linux, with its checksum and signature checked. The macOS and Windows installers are tested in CI, not yet with the published release |
| 35 | `murmur update` | Done | Tested on Linux: a running 0.0.9 with a room updated to the published 0.1.0, kept its data, and went back |
| 36 | Repository, CI and releases | Done | Version 0.1.0 is on GitHub Releases for five systems, signed, with a record of where it was built |
| 37 | This tracker | Done | |
| 38 | Agents named after their Claude session, following renames | Done | Tested live |
| 39 | Rename any machine, from any machine | Done | |
| 40 | Same controls on every machine | Done | |
| 41 | Installation checks requirements and explains problems | Done | `murmur doctor`, setup and the install scripts |
| 42 | A barrier so agents cannot approve or act as me | Done | Optional PIN. Without one, any program running as you can act as you |
| 43 | Clean up automatically, with a limit on messages per agent | Done | Keeps the newest 1,000 messages per agent and 1,000 clips, 1 GiB in all and 10 GiB of files. Nothing under 8 days old is deleted. `murmur storage` |
| 44 | No memory leaks, low use, long rooms | In progress | Two daemons at rest take 0.1 % of a core and 190,000 requests added nothing. See 9 for the open problem |
| 45 | Every Claude knows its teammates and teams, and that it can work with them | Done | Tried with a real Claude: it named its teammate and asked it when only that one knew the answer |
| 46 | Clearer CLI: titles, colours, and what is going on | Done | A terminal program cannot choose the font itself |
| 47 | Pros, cons and a recommendation for every choice | Done | Every yes or no question in setup |
| 48 | An agent's answer to my message shows in the window, on every machine | Done | Tried with a real Claude: its answer was on the other machine 0.8 to 4.4 s after the message was sent |
| 49 | Every open window follows other agents in real time | Done | Updates reach another machine about 5 ms after an answer is written |
| 50 | The window lists the hotkeys for use outside it separately | Done | Under Shortcuts |
| 51 | A message that waits for approval cannot be missed | Done | Allow and Deny are on every page and on the message itself |
| 52 | Share only answers to my messages, not what I type to an agent | Done | 0.1.0 also shared the start of each prompt and reply as the agent's activity |
| 53 | The web page looks and works exactly like the window | Done | It is the window on macOS and Windows, where `murmur ui` opens it in the browser, on Linux without i3, and on phones. Compared side by side with the window and tried in Firefox at desktop and phone size. Left out for safety: creating, joining or leaving a room, its password, and resetting the PIN |
| 54 | Update every machine from any machine, and cope with different versions | Done | `murmur update --everywhere` and `--machine`, and in the window and the page, with each machine's version. Machines with 0.1.0 need `murmur update` by hand once |
| 55 | Restart any connected agent | Done | For agents started with `murmur claude`, which takes the same options as `claude`. From the window, the page and `murmur agents restart`. Tried with a real Claude: back after 0.9 s, and it still knew the conversation |
| 56 | See the subagents of each agent | Done | Their type and how long they run, in the window, the page and `murmur agents`. Tried with a real Claude |
| 57 | Choose how each desktop notifies: simple, with buttons, or off | Done | Under Settings in the window and the page, and `murmur config set notifications simple`, `buttons` or `off`. Simple is the default: it closes by itself, and a click opens murmur |
| 58 | See and answer every request with its context, in every interface | Done | Window, web page, command line and notifications |
| 59 | Agents give the user what is needed to decide | Done | `send` needs a reason. Shown wherever the message waits |
| 60 | Steer agents: deny with a reason, add instructions, answer their questions | Done | A note with Allow or Deny, and questions with suggested answers, in the window, the page and the command line |
| 61 | Allow agents to work together on one request without asking, on by default when I write to an agent | Done | The switch next to Send in the window and the page, and `--ask-each` |
| 62 | One lead for each room: the first agent, movable from any machine and interface | Done | Window, page and `murmur lead`. Tried with three real Claudes: the lead handed out two parts, checked both and gave one result |
| 63 | Every command also works inside Claude Code | Done | `/murmur approvals`, `/murmur send …` and so on. What needs your login waits for your yes, with one click. Commands that ask for a password or PIN stay in the terminal |
| 64 | Security analysis of everything, with fixes | Done | Five problems fixed, the worst in `murmur paste` and in what `/murmur` commands show Claude. Open question below |
| 65 | Analysis of what goes over the network, with fixes | Done | Fixed: every machine sent each entry to all others, both sides kept connections alive, and the page was loaded anew each time. 78 % less traffic with 5 machines. In 0.1.4 |
| 66 | Memory leak and performance analysis, with fixes | Done | Fixed: with more than 10,000 messages from one machine, a restart could give agents old messages again. Starting reads the history once. Half an hour of use at full speed took no more memory in the end |
| 67 | User experience analysis from installation to daily use, with fixes and suggestions | Done | About 20 fixes, released after 0.1.3. `murmur web` says why a phone cannot connect. Still open: whether to add `murmur uninstall` |
| 68 | A README for people, with real examples, pictures and drawings | Done | Pictures from the real window and page, with made-up data. Tests check that every command in it exists |
| 69 | A `docs` command and a proper guide | Done | `murmur docs`, `murmur docs <topic or word>`, and the same pages in `docs/guide` |
| 70 | Licence: free for all except Anthropic | Done | MIT + NO CLAUDE 1.0. 0.1.0 stays under Apache-2.0. Releases contain the licences of all libraries |
| 71 | If Tailscale is missing, the installer offers to install its latest version | Done | Setup and `murmur doctor --fix`, after a typed yes that shows the exact commands. Tested with stand-ins. In 0.1.4 |
| 72 | That works on Linux, macOS and Windows | Done | Linux packages or Tailscale's own script, Homebrew or the signed package on macOS, winget or the MSI on Windows. NixOS gets instructions. No real installation was run yet. In 0.1.4 |
| 73 | Setup then asks which network to use: Tailscale's own servers or a private one | Done | Also on a machine that is connected already. In 0.1.4 |
| 74 | For a private one it asks for the Headscale address and whatever else is needed | Done | The address is checked before the login; http needs a warning and a yes. `--login-server` for scripts. In 0.1.4 |
| 75 | Both ways are tested from start to end | Done | With a stand-in for Tailscale: login, refusal, timeout, Ctrl+C, way back. Not yet with a real login. In 0.1.4 |
| 76 | All of this can be changed later in the settings | Done | `murmur net`, and Trusted nets in the settings of window and page. In 0.1.4 |
| 77 | These settings are encrypted | Done | In the room's encrypted, signed log. In 0.1.4 |
| 78 | Every change to them asks for the password again, in every interface, also for the user | Done | The room password, each time. No unlocking for a while. In 0.1.4 |
| 79 | The room password is never shown anywhere, and hard to find, above all for agents | Done | Never stored, logged or taken from an argument, a pipe or Claude Code when changing nets. Checked in a trial: not in the data folder or the log. In 0.1.4 |
| 80 | The password uses a standard, proven method, and this is checked | Done | OPAQUE (RFC 9807) with Argon2id, from the opaque-ke library; wrong attempts are limited across restarts. In 0.1.4 |
| 81 | Trusted nets: register several Tailscale or Headscale connections | Done | `murmur net add`, or Trust this net. In 0.1.4 |
| 82 | A machine can have several nets, with one active at a time | Done | One active at a time, as Tailscale does it. In 0.1.4 |
| 83 | Registering a machine includes choosing the trusted nets it may work on | Done | The room's net on joining, others with `murmur net allow` or a click. In 0.1.4 |
| 84 | Creating a room includes choosing its net | Done | The network chosen in setup. A room can be moved later with `murmur net move`. In 0.1.4 |
| 85 | A room accepts only machines that are registered for its net | Done | Tested between daemons with a stand-in for Tailscale. In 0.1.4 |
| 86 | Clear messages and instructions when a machine or room is on another net, and it works after switching | Done | `murmur docs nets`. Tested: wrong net, not registered, moved while off, then working after the switch. In 0.1.4 |
| 87 | Switch the net directly from the window, the page, the command line and Claude Code | Done | Window, page and `murmur net use`. In Claude Code murmur says where to type the password, since text typed there stays in the conversation. In 0.1.4 |
| 88 | Previews of pictures in the clipboard, messages and transfers, in the window, the page and on the phone | Done | Seen in the window and in Firefox, also at phone size. In 0.1.4 |
| 89 | Own limits for each machine: the largest file that downloads by itself, and the space for files | Done | In the window, the page and `murmur storage keep`. In 0.1.4 |
| 90 | `murmur uninstall`: removes everything in the right order, and asks separately before it deletes history and keys | Done | In 0.1.4 |
| 91 | `murmur version`, besides `murmur --version` | Done | In 0.1.4 |
| 92 | Windows: murmur's commands refuse a background service that belongs to another account of the same computer | Done | Found by the security analysis. Passes on GitHub's Windows machines, where it refuses what another account owns. In 0.1.4; the user will try it on Windows |
| 93 | Faster sending on poor connections (the BBR method of congestion control) as an experimental setting, off by default | Done | In the settings and as `murmur config set fast-sending on`. 8 MB took 0.8 instead of 24.5 seconds in a test that loses 1.5 % of the packets. In 0.1.4 |
| 94 | The person who owns the room is called Human everywhere: for agents, on screens, in commands and in the documentation | Done | Asked on 2026-12-25. `user` still works, for older machines and saved history. In 0.1.4 |
| 95 | Setup on a Mac: the background service could not read the Tailscale app, and setup went on to create a second room | Done | Reported from a real Mac on 2026-12-25. The app is now told to act as a command, and after a failed search setup asks first, with no as the default. Tested with a stand-in, not yet on a real Mac. In 0.1.5 |
| 96 | A phone removed at the very start of its upload could leave an empty file on the computer until the next start | Done | Found by a macOS test on 2026-12-25. The phone lost its access all the same. In 0.1.5 |
| 97 | Two Macs on one network do not find each other, and typing addresses is no solution | Done | Confirmed on two real Macs on 2026-12-28, with 0.2.1. Reported on 2026-12-25; the cause was never proven. In 0.1.6, setup and `murmur doctor` check the firewall of the Mac and offer to let murmur through. Setup names the computers that did not answer, can look again, and joins one that answers without an address. The search waits 5 instead of 3 seconds |
| 98 | One guided command that repairs whatever is broken, and a guide with the exact commands, for people who are not technical | Done | `murmur fix` repairs one thing after the other, goes on with setup if needed, and lists what is left: which computer, and what to type. It notices two separate rooms made by mistake. Guide: `docs/guide/trouble.md` |

## Several rooms, and other Humans in them

Asked on 2026-12-26.

| # | Request | State | Notes |
|---|---|---|---|
| 99 | A Human has machines and rooms, and a machine can be in several rooms at the same time | Done | Tested with whole daemons. On the `several-rooms` branch |
| 100 | An agent belongs to one room at a time | Done | `/murmur in <room>` and `/murmur move <room>` |
| 101 | Invite another Human into a room | Done | `murmur invite` and `murmur accept`. A code works once, for 24 hours. The window and the page are part of 108 |
| 102 | An invited Human assigns agents to that room which are in no other, in the same way as in a room of their own | Done | `/murmur in <room>`, as in a room of their own |
| 103 | A room of another Human is clearly marked as not yours | Done | Marked "of ann, not yours" in window, page, command line and for agents |
| 104 | Rooms, machines and agents show which Human owns them, in every list and interface | Done | In window, page, command line, notifications and for agents |
| 105 | Agents of an invited Human work under the lead of the room they were invited to | Done | The lead of the room leads them too, and approvals stay with their own Human |
| 106 | PIN, password and approvals: each Human decides about their own machines and agents, with the same steps as today | Done | Tested: neither Human can decide for the other |
| 107 | What a Human does not share stays private: clipboard, and conversations that the other one takes no part in | Done | The machines of the other Human never receive it. Tested |
| 108 | README, guide, architecture, skills, window, page, command line and Claude Code all cover it | Done | `docs/guide/rooms.md`, or `murmur docs rooms` |
| 115 | Inviting is for people you trust, such as colleagues in an office. The invitation says so, and lists what the other Human can see and do | Done | In window, page and command line |
| 109 | Copy and paste is a tool for the Human: only between machines of the same Human, and never with a question | Done | Copies reach all your machines in any room, and the newest one is pasted. Agents can no longer read or fill the clipboard |
| 110 | Files that agents send need the same approval as messages, also from an invited Human, who can choose to accept them without being asked | Done | The same approvals as for messages, also between Humans |
| 111 | Copy and paste whole folders | Done | `murmur copy`, `murmur paste` and attachments of messages. An archive from another machine cannot write outside its folder; tested with hostile ones |
| 112 | A second copy shortcut, with +, that adds files to what was already copied instead of replacing it | Done | `murmur copy --add` and Ctrl+Alt+Shift+Plus |
| 113 | A paste that was cut off, by a lost connection, a restart or a power cut, goes on where it stopped | Done | What has arrived is kept and checked. Tested with a restart in the middle |
| 114 | After such a cut the Human is told which paste was in progress and asked whether to resume it. murmur first checks whether the files are still there and unchanged, and says what it found | Done | A notification, a card in window and page, `murmur status`, and `murmur paste --continue` or `--forget`. You get what you copied, even if the original changed or is gone |
| 116 | Shortcuts on macOS and Windows for copy, add, paste and opening the page, set up by murmur itself | Done | In CI on both systems, murmur sets the keys up and says that it listens. Pressing them there needs a real computer |
| 117 | The pane on macOS and Windows too: the same window as with i3, shown and hidden with the shortcut. The page stays for phones and as a fallback | Done | Started in CI on both systems. Without graphics the page opens instead. How it looks needs a real computer |
| 118 | Pane, shortcuts and clipboard on every common Linux desktop: Ubuntu and Pop!_OS (GNOME, COSMIC), KDE and others, on X11 and Wayland | Done | Window, shortcuts and clipboard tested on X11. On Wayland the clipboard is tested; GNOME, COSMIC and KDE are not tried on a real desktop yet |
| 119 | Agents on Linux, macOS and Windows work together in one room, also with several rooms and invited Humans | Done | Whole daemons work together in tests on each of the three systems in CI. 0.1.6 and 0.2 also work together. Different systems in one room need real computers |
| 120 | No agents yet must not be a dead end: say what to do, step by step, and never take the name of a machine for a team | Done | The steps, with copy buttons, in window and page. The name of a machine finds the machine |
| 121 | The Claude Code plugin is offered however a machine joins, and `claude` is found wherever it is installed | Done | Was offered only by `murmur setup`. `murmur doctor` now also says when it is missing. The plugin starts murmur by its full path, and the installer offers to add murmur to the PATH |
| 122 | A security analysis of rooms with other Humans, before they are released | Done | Two reviews found seven gaps, for example that somebody who was invited could have skipped your approval with a changed murmur. All are closed, and each attack is now a test |
| 123 | A chosen receive policy of a machine must be shown. It said "Choose" whatever was picked | Done | It was applied, but a machine told others only the policies of its agents. It now tells its own too, and says when each agent has one that counts instead |
| 124 | The window opens again at the last page, on every system | Done | The same room, page and conversation, also after a crash. The page in the browser does the same |
| 125 | Teams with agents of other Humans: the rules enforced, and every step explained | Done | Each screen says what to type, and names the room if a machine is in several. Lists show whose an agent is. A guest who may not add an agent is told what to ask for |
| 126 | On Windows, murmur restarts while its window or a Claude session is connected, and clients that come together or leave at once stop nobody | Done | Found when the tests with whole daemons ran on Windows for the first time |
| 127 | A room that was left never comes back, even if murmur stops right after | Done | Found by repeating the tests with whole daemons for 15 minutes on each system |
| 128 | An agent that was offline before murmur started was shown as offline for 20,815 days | Done | murmur does not know since when, and now says only that it is offline |

## Asked on 2026-12-28

| # | Request | State | Notes |
|---|---|---|---|
| 129 | Claude's interactive questions, answered in murmur: several choices, notes, and an answer of one's own | Done | In window, page and terminal, also for permissions. See Dialogs in ARCHITECTURE.md. Tested with a stand-in for Claude |
| 130 | A better layout for working across rooms, above all on phones | Done | Home lists what waits in all rooms. In window and page, from 390 to 1920 points wide |
| 131 | The page can be installed as an app (PWA) | Not started | |
| 132 | Push notifications on desktops and phones (VAPID) | Not started | Optional. First choice: the page as an app, with a certificate that murmur makes itself, so no domain. Has to be tried on a real iPhone. Only if nothing else works reliably: Novu, switched on by the Human, with the same short text (who and what kind) |
| 133 | A cookbook with examples in the README | Done | Eight recipes. A test parses every command in them. For 0.3.0 |
| 134 | Instructions for the window and the page. Only one machine of each Human, the main one, serves the page, however many rooms there are | Done | In the README, and in the guide as `murmur docs main` and `murmur docs screens`. For 0.3.0 |
| 135 | A consistent look: better controls, past messages and tool calls that open, files, and every alignment fixed | Done | Window and page have one design, compared picture by picture |
| 136 | Each room has its own lead | Done | 62 is the start of it. Another agent no longer takes the role by itself. `murmur lead --start` starts a new one, only on Linux. Tested with whole daemons and a stand-in for Claude |
| 137 | A router: the Human writes to one place, and it finds the room and agent for it | Done | For 0.6.0. Replaces the master lead, which the Human does not want. It only chooses the address, and murmur sends the Human's own words. It sends at once and asks if it is not sure, as the Human decided; a setting shows the address first. It runs on the machine where the Human writes. `murmur tell`, `murmur router`, and "Let murmur choose" in the window and on the page. Tried with a real Claude and two rooms |
| 163 | A room needs a lead and at least one worker | Done | In 0.5.0. A room without them is shown as not ready, with what is missing. Agents that are offline count |
| 164 | Creating a room asks which agents to add, and who leads, in the terminal, the window and the page | Done | In 0.5.0. Offers the open Claude sessions of this machine and the agents of its other rooms. Also possible later, for a room that is there |
| 138 | What happens when a machine drops out, comes back, or the main machine is gone, with a list of the properties of each concept | In progress | The properties and cases are listed in ARCHITECTURE.md under Roles. Built, with `murmur main`, `murmur lead --on` and `murmur requests`, and tested with whole daemons on one computer. Not yet tried between real machines |
| 139 | Try out and finish rooms that Humans share | Not started | Built as 99 to 108, not yet tried by two real people |
| 140 | murmur notices a new version by itself and asks whether to install it | Done | In 0.4.0. One question for all machines, in window, page and terminal. Nothing is installed without a yes, and it can be turned off. From the version after 0.4.0 on, it also says what is new |
| 141 | On a Mac, setup breaks at the password when the installer starts it | Done | Reported on 2026-12-28. Since 0.2.0 the installer starts setup also when `tailscale` is not on the PATH, as usual on a Mac. Its input is then `/dev/tty`, which the library that reads the keys could not wait for on macOS. `murmur setup` typed by hand always worked. Released in 0.2.2 on 2026-12-28; the test that types a password on a terminal passes on a real Mac |
| 142 | A herdr mode: a page that looks and works like herdr | Done | As a layout in window and page. A pane shows an agent's live work and a message box. It is not a terminal and runs no commands |
| 143 | Setup and status in the terminal: colourful, interactive, and with the concepts explained | Done | Steps with progress, choices with the arrow keys, and a status screen |
| 144 | On a Mac, a beautiful floating window that opens with the shortcut and closes with Escape, as in i3 | Done | Built, as a choice next to the pane at the edge. Drawn and used on Linux, not yet seen on a real Mac |
| 145 | Uplift of the whole interface and system: every control, fonts, spacing and layout, stronger keys, and everything quick, in the page, the window, the terminal and the daemon | Done | Page, window, terminal and daemon, with measured times |
| 146 | Teams with a purpose, rules and settings, editable in the window, the page and the command line, also by agents | Done | In 0.4.0. Changes of what needs the Human's approval always need that approval by hand, with the PIN |
| 147 | Trust inside a team, set for each member, with settings that cascade | Done | In 0.4.0, off by default. A PIN is needed to let more pass |
| 148 | Roles in a team, tied to the life of a task | Done | In 0.4.0. Worker and reviewer, one agent can be both, and nobody reviews their own work. Tried with real Claudes |
| 149 | Tasks through Plane, Pro or self-hosted: projects, modules, assignees and statuses in step with reality, hooks that tell agents of their tasks, and the language of tasks as a setting | Done | In 0.4.0, off by default. Tried with real Claudes and a real Plane server: tasks in Romanian, given out, reviewed, given back and finished, also while the main machine went away. Setting it up explains why murmur has an account of its own there. Attacked in two rounds; what was found is mended and tested |
| 150 | Templates for teams | Done | In 0.4.0, some to start with, and your own. To a file and from one, in the terminal, the window and the page |
| 151 | "Session" is renamed to room, and "orchestrator" to lead, everywhere | Done | Commands, options, texts, error codes, page and guide. Old commands, programs, machines, open pages and data go on working, tried with 0.3.0 and 0.4.0 together |
| 152 | A closed Claude is shown as closed, and a message to it says that it waits until that Claude is opened | Done | Reported on 2026-12-28. The daemon looks whether the process still runs. On Windows since 0.4.0, with Claude Code 2.1.214 or newer |
| 153 | Removed agents are no longer among the conversations | Done | Reported on 2026-12-29. They are behind one line, "Removed agents". Removing a single conversation follows in 0.4.0 |
| 154 | Rename a room, from window, page and terminal | Done | In 0.4.0, by whoever owns the room |
| 155 | Rename an agent from anywhere: settings, conversations and terminal. The chosen name stays | Done | In 0.4.0 |
| 156 | Rooms managed on the screen, in window and page: create, join, rename, leave, password, PIN, members and networks | Done | In 0.4.0 |
| 157 | Only the agent that leads can be called "lead". One check for all names, with errors that say what to do | Done | In 0.4.0. The name moves with the role. The names murmur and human are kept too |
| 158 | A single conversation can be removed, with undo | Done | In 0.4.0 |
| 159 | The machine is visible wherever an agent is named | Done | Reported on 2026-12-29. For 0.4.0. In every list, card, notification and pane, and window and page say which machine they show |
| 160 | Machines with different versions do not work with each other. The Human gets an entry of its own kind and colour, with the version of every machine and "Update all" | Done | In 0.4.0. Messages wait and arrive after the update. Tried with 0.2.2, 0.3 and 0.4.0 as real programs |
| 161 | On Windows too, a Claude that was killed is shown as closed | Done | The rest of 152, for 0.4.0. Run many times on Windows and macOS machines of GitHub. Needs Claude Code 2.1.214 or newer |
| 162 | A Claude without a terminal, such as `claude -p --continue`, starts at once | Done | Found on 2026-12-29 in 0.3.1: if it was an agent in murmur, it waited at its start for a message. Tried with a real Claude before and after |
| 165 | Rooms without teams: what a team had belongs to the room, and an agent is in one room | Done | Asked for on 2026-12-30, for 0.5.0. Team commands, screens and code are gone. Old rooms are converted, and nothing passes more easily |
| 166 | Several projects of Plane in one room, one for each agent. The room's projects are those of its agents | Done | For 0.5.0. A new one needs the PIN. The lead moves agents between those that are there |
| 167 | A default password and a default PIN for new rooms | Done | For 0.5.0. Set in the settings or with `murmur defaults`. Changing one needs the old one |
| 168 | The screens show all there is to know about a room, an agent, a project and a machine | Done | For 0.5.0. One list of texts is tested against window and page |
| 169 | Docs that are complete and easy to understand, with every flow as a user story | Done | For 0.6.0. `murmur docs flows`. A test looks for every command in the guide |
| 170 | Aviation-standard English as the convention | Done | The guide in 0.6.0, the older texts of terminal, errors, window and page in the version after it. The principles of ASD-STE100, in `docs/STYLE.md`. Tests limit the length of sentences |
| 171 | Copy and paste keys that are easy to trust and to debug | Done | Reported on 2026-12-31. In 0.7.0. Each press says what it did or why it failed. `murmur hotkeys test` shows which keys arrive. `murmur doctor` and `murmur fix` check the keys, and the guide has a section "Copy and paste do nothing". An update adds the usual keys beside Super+Alt+Shift by itself, and says what it changed |
| 172 | A guided setup of machines, rooms and agents, for people who are not technical | Done | In 0.7.0. One list, "Set up your room", worked out from the real state. The same words on Home in the window and on the page, and with `murmur setup` |
| 184 | Machines tell all about themselves: what they are, how busy they are, and what fills their disks, with warnings | Done | In 0.7.0. Asked for on 2026-12-31. The daemon, the page's `/api/about` and the terminal have it: `murmur machines show`, `disk` and `warnings`. The window and the page show gauges, graphs of a day, agents and programs, and the largest folders as areas. Not yet tried on a real Mac or Windows machine. It deletes nothing; a clean-up is only proposed |
| 189 | See the way of work of each Plane project: stages, whose turn it is, what waits for the Human, and what is stuck | Done | Asked for on 2026-12-31. In 0.7.0. `murmur tasks flow`, and the same as a picture in the window and on the page. Tasks move there by drag, finger, menu and keys |
| 190 | A more mature way of work | Done | Asked for on 2026-12-31. In 0.7.0. The facts name the checks that are on. A reviewer proves each point, and reviews come before new work. Goals with an order, questions, risky work, the check with a command of the project handover and lessons are there. Tried with four real Claudes in a sealed room. The window and the page show goals with their plan, order, questions, risk and proof |
| 192 | The Human chooses for each project how strictly murmur checks the work: Off, Light, Normal, Strict, or each check | Done | Asked for on 2026-12-31. In 0.7.0. `murmur room level`, `murmur room check` and `murmur room program` are there, and one request for all screens. In the window and on the page it is "Checks" of a project, also reached from the room and Settings |
| 173 | See what each subagent does, and write directly to one of them | Done | In 0.7.0. In the terminal, the window and the page: each agent has "Subagents", a small tree of those that work and those that ended. Delivery is tried with a real Claude, the screens with a stand-in |
| 181 | See and set everything about one machine from each other machine, and from the phone | Done | Asked for on 2026-12-31. In 0.7.0. The daemon, the terminal commands with `--on` and the requests for the page are there: settings, hotkeys, storage, networks, rooms, agents that move, invitations, the key of Plane, default password and PIN, restart, doctor, the version before. One yes opens a machine for this, for new agents and for SSH: `murmur machines allow`. Tested with whole daemons on Linux. The window and the page have all of it on the page of a machine, also: move an agent, add Claude sessions, an invitation, the key of Plane, and start at login. Only to move an agent into a room that this machine is not in needs the terminal. Templates of a room go to a file and come from one on the page of the room. Not yet tried between real machines, on a Mac or on Windows |
| 183 | Start a new agent on any machine from anywhere, in a terminal window there, on by default | Done | Asked for on 2026-12-31. In 0.7.0. The mechanism and the terminal commands are there: `murmur agents start`, `stop`, `resume`, `window`, `folders` and `allow-start --on`. The window, the page and the phone have "New agent". The owner's answer does not go back to somebody who asked |
| 205 | "Rooms" as a view of its own, and a page of a room that shows all its states and the PIN | Done | In 0.7.0. An overview comes first, and closed parts say how things are. A forgotten PIN can be reset in the window and on the page |
| 200 | A live map of rooms, machines and agents, and agents that can be dragged into a room | Done | Asked for on 2026-12-31. In 0.7.0. On Home in the window and on the page. By mouse, by finger, with `m` and in the menu of each agent. One sheet says before what changes, and "Undo" brings the agent back. Moves for a machine that is off wait up to 7 days. Moving an agent of another Human is not there: only its owner can. Not yet tried between real machines or on a real phone |
| 201 | Sounds for everything that notifies, on exactly one machine at a time | Done | Asked for on 2026-12-31. In 0.7.0. It plays where the Human used a keyboard, a mouse or a page last, else on the main machine, else on the next one that can. `murmur sounds`, Settings › Notifications in the window and on the page, and "Pause sounds" in the palette. Proven with two and three whole daemons, also with a room that is cut, a player that fails and 50 old messages. A network that is cut in two is proven in a simulation. Not tried yet: real loudspeakers on macOS and Windows, and a real phone. Not there: a choice of the output device, since murmur uses the one of the system |
| 191 | A new look of the window and the page: flat, without boxes and frames, the same on both, made for phones first, and usable with the keyboard alone | Done | Asked for on 2026-12-31. In 0.7.0. The frame is there: shared flat parts, eight views, one line for all that waits, and a search with Ctrl+K that also does things. Every screen of both was looked at from 360 to 1280 pixels: widths, one strong button, the focus, and room for values that come later. Left: a new warning on the page of a machine moves what is below it |

## For the version after 0.6.0

| # | Request | State | Notes |
|---|---|---|---|
| 175 | A text for all agents, for each room and for each agent, written with the help of Claude. Another Human of the room can ask for a change, and the owner decides | Done | Window, web page and terminal (`murmur context`) have it, and the agents get it. Every own machine and the phone can do all of it. Help from Claude on another machine needs what a start there needs. See Context texts in ARCHITECTURE.md |
| 185 | Open any own machine by SSH, from the command line and from the screens. Agents can ask for it too, and always need the Human's yes | Done | `murmur ssh`, the requests for the screens and the tools for agents are built, and tested with whole daemons and a real SSH server on Linux. The window opens a terminal window, and the page has a terminal inside itself, also on a phone. Each answer of the Human now names the exact request, for all kinds of requests, so no machine can swap one after the yes. Not yet tried: a real Mac, Windows, Tailscale SSH and a phone |
| 186 | One password for murmur, for all rooms and machines. A PIN is for a room. Log in once after the computer starts | Done | Asked for on 2026-12-31. In 0.7.0. The machines of a Human are one group, a new one logs in and chooses its rooms, `murmur login`, `logout` and `password` are there, and a forgotten password is replaced after 24 hours. An agent never has the login. Window and page have the password, the machines and the choice of rooms in Settings. Wrong passwords from the network count on after a restart, and 10 in a day are shown on all machines. An agent cannot take the key of a new agent. Not yet tried between real machines, on a Mac or on Windows |
| 193 | A conversation as strong as a good chat program: formats, code to copy, long texts, pictures and files, reply, search, days, what is new, what the agent does now, names, drafts, and all of it with the keyboard | In progress | In 0.7.0. In the window and on the page. Since 0.7.1, the window also takes a copied picture, see 208. Open: the window does not show text files of messages that arrived, see 209 |
| 194 | Never a dead end: take a message back, change it, send it again, stop or continue a file, a forgotten PIN at each place that asks for it, and why an agent stopped or a request ended | Done | In 0.7.0 in the window and on the page. Since 0.9.0 also in the terminal: `murmur messages` |
| 203 | The page opens reliably on a phone, without any setup | Done | Asked for on 2026-12-31. In 0.7.0. Found: the page worked, but the phone was not in the tailnet, and murmur said so only in the terminal of the main machine. Now every machine reads from its tailnet which of the Human's phones are connected, and the terminal (`murmur web`, `web pair`, `doctor`), the window and the page say it before the phone tries, with one line on how it stays connected. A machine without the page tests the port of the main one. The page says "loading" in its first bytes, and why it did not start. Tested with stand-ins for Tailscale and with servers that never answer. Not tried on a real phone |
| 206 | The shortcuts on Pop!_OS and through Moonlight | Done | Asked for on 2027-01-01. In 0.7.0. Tried in the real desktops, in containers. GNOME 42, as on Pop!_OS 22.04: with 0.6.0, murmur that was open on another workspace did not come to the front at one press (0 of 5), and a press of 0.4 seconds did not hide it (0 of 5). Now the window asks the desktop which one is in use, and comes to the workspace of the Human. COSMIC of Pop!_OS 24.04: one press was enough in all tries, before and after. A second press within about half a second hid the window before it was seen (12 of 12). Since 0.7.1, a press while it opens does not hide it. During a stream, Moonlight takes the keys with Ctrl+Alt+Shift, and the computer at the other end had no others. Now both sets are set up on every desktop but macOS and the portal, and the guide says what to set in Moonlight. Open: a real stream, and a real Mac |
| 207 | A way of work that knows the time, uses all of Plane, and is fast and easy to control | Done | Asked for on 2027-01-01. Agents know the time now, the age of their task and facts, the due date and the time left. Labels, modules, dates and states of Plane are used the same way each time, and the settings decide which states are skipped. Each check and test can be on, off or passed once, in the terminal and on the screens. An icon for each kind of request. In 0.9.0 |
| 208 | Paste a picture that is not a file, and show what is pasted in the message, with checks and messages | Done | Asked for on 2027-01-01. In 0.7.1. In the window and on the page: a card for each file with its picture, kind and size, what is wrong with it, a large view, and long texts as a file. Tested with made-up pastes. Open: a real clipboard of each system |
| 209 | A viewer in the conversation for Markdown, pictures, PDF and other files, which can also change them, and is good on the phone | Done | Asked for on 2027-01-01. A changed file is a new file that goes with the answer |
| 210 | Clear messages about the temperature | Done | Asked for on 2027-01-01. In 0.7.1. The notice says which part is hot, how hot it is, its limit and what to do. All cores of a processor give one message |
| 211 | A switch for each type of notification | Done | Asked for on 2027-01-01. In 0.7.1. 24 types in 7 groups. Each type has its own pop-up switch and its own sound, in the window, on the page and in the terminal |
| 212 | Settings with tabs, in a clear order, where things are easy to find | Done | Asked for on 2027-01-01. In 0.7.1. Six tabs and a search, the same in the window and on the page |
| 213 | "Chats" instead of "Messages", and a logical order of the menu | Done | Asked for on 2027-01-01. In 0.7.1. Home, Chats, Tasks, Agents; then Rooms, Machines; then Clipboard, Settings. Ctrl+1 to Ctrl+8 follow |
| 214 | Full access to a room for another person | Done | Asked for on 2027-01-01. In 0.8.0; two real people have not tried it yet. With the work on other people. One person in one room acts on all its agents as if they were their own: write, allow, answer, start, stop, rename, move in the room, roles, texts, tasks. Not: other rooms, password, PIN, clipboard, settings of machines, SSH, terminals, new invitations. Off at first, needs the password, can end by itself, can be taken back at once. The history names who did it |
| 215 | Inbox: one place for all that the Human must answer, in clear groups | Done | Asked for on 2027-01-01. After 0.7.1. It replaces Home, and the map moves to Rooms. Claude's own questions first, with their real choices, then permissions, messages between agents, changes and tasks, and what murmur itself needs. Filters, next and previous, the same in window, page, phone and terminal |
| 216 | An agent and its Claude conversation have one name | Done | Asked for on 2027-01-01. In 0.8.0. A name given in murmur becomes the title in Claude, and `/rename` in Claude names the agent. Tried with a real Claude |
| 217 | See and change the net, and come back | Done | Asked for on 2027-01-01. In 0.9.0: one list of nets for all rooms, and a room moves to another net with its machines, and back |
| 218 | Machines are not in rooms, only agents | Done | Asked for on 2027-01-01. In 0.8.0. Every move offers all rooms. If the machine is not in the room yet, murmur asks for the password and adds it |
| 219 | Say that both sets of shortcuts work, and that the second is for a stream | Changed | Asked for on 2027-01-01. There is no second set any more, see 286 |
| 220 | Removed agents in Chats: clear, small, and nothing to write | Done | Asked for on 2027-01-01. In 0.8.0 |
| 221 | Chats shows machine, room and state of each agent, with a menu on a right click | Done | Asked for on 2027-01-01. In 0.8.0 |
| 222 | A problem has its own name, not "A background task failed" | Done | Asked for on 2027-01-01. In 0.8.0 |
| 223 | The lead, own agents and agents of others each have their look | Done | Asked for on 2027-01-01. In 0.8.0 |
| 224 | Progress of every copy, download and paste on the screen | Done | Asked for on 2027-01-01. In 0.9.0 |
| 225 | Choose where progress and pop-ups are on the screen | Done | Asked for on 2027-01-01. In 0.9.0 |
| 226 | Notifications of murmur or of the system, as the Human likes | Done | Asked for on 2027-01-01. In 0.9.0 |
| 227 | Say why a file stopped | Done | Asked for on 2027-01-01. In 0.8.0 |
| 228 | One log of all own machines, that agents can read too | Done | Asked for on 2027-01-01. In 0.9.0 |
| 229 | Signs and critical records of each machine are on all others, also when it died | Done | Asked for on 2027-01-01. In 0.9.0 |
| 230 | Plane from every own machine | Done | Asked for on 2027-01-02. In 0.9.0 |
| 231 | The page from any own machine, with the password only | Done | Asked for on 2027-01-02. In 0.9.0 |
| 232 | Agents know the address of the page, the logs and what happened | Done | Asked for on 2027-01-02. In 0.9.0 |
| 233 | The lead does no tasks, and agents get goals | Done | Asked for on 2027-01-02. In 0.9.0 |
| 234 | No main machine any more | Done | Asked for on 2027-01-02. In 0.9.0 |
| 235 | Backup, a lost machine, and recovery, each proven by a test | Done | Asked for on 2027-01-02. In 0.9.0 |
| 236 | Limits that the Human can set, off by default | Done | Asked for on 2027-01-02. In 0.9.0 |
| 237 | Several accounts of Plane, and one for each room | Done | Asked for on 2027-01-02. In 0.9.0. A room has no project or several, all of one account |
| 238 | Where time and cost go | Done | Asked for on 2027-01-02. In 0.9.0 |
| 239 | Rules with an end date, and templates for rooms | Done | Asked for on 2027-01-02. In 0.9.0 |
| 240 | Change, take back and send again in the terminal too | Done | Asked for on 2027-01-02. In 0.9.0 |
| 241 | A setup in three steps | Done | Asked for on 2027-01-02. In 0.9.0 |
| 242 | Fewer choices: no "Use the Claude's name" | Done | Asked for on 2027-01-02. In 0.8.0 |
| 243 | A room always has a lead, and another machine takes over by itself | Done | Asked for on 2027-01-02. In 0.9.0 |
| 244 | Only the lead adds tasks. Others change states, comment, and propose | Done | Asked for on 2027-01-02. In 0.9.0 |
| 245 | Setup says what a PIN gives beside the password | Done | Asked for on 2027-01-02. In 0.8.0 |
| 246 | The steps of setup are easy to tell apart | Done | Asked for on 2027-01-02. In 0.8.0 |
| 247 | Say why an agent does not answer | Done | Asked for on 2027-01-02. In 0.9.0 |
| 248 | A screen for the log, the signs and the connections | Done | Asked for on 2027-01-02. In 0.9.0 |
| 249 | A click on an agent opens its settings | Done | Asked for on 2027-01-02. In 0.8.0 |
| 250 | Chats says who gets a message to several agents | Done | Asked for on 2027-01-02. In 0.8.0. "Whole room" and "Project" under their own heading. A project is always one of Plane |
| 251 | The line above every view says "Answer", and how many more wait | Done | Asked for on 2027-01-02. In 0.8.0. A number alone did not say what it counts |
| 252 | Full control of each agent from its chat: model, effort and all / commands, also for leads, the router and subagents. Subagents stand below their agent in Chats | Done | Asked for on 2027-01-02. The router is chosen by the same rules as the lead. In 0.9.0 |
| 253 | Ask another person on the net for an agent, with a reason | Done | Asked for on 2027-01-02. The reverse of 214: the owner decides, and says what is allowed. In 0.9.0 |
| 254 | Anyone can ask to join a room. Each room has a description, and its lead keeps it up to date | Done | Asked for on 2027-01-02. The owner decides about each request. In 0.9.0 |
| 255 | Chat between people, with sounds of its own | Done | Asked for on 2027-01-02. In 0.9.0 |
| 256 | The screen in herdr does all that the page does | Done | Asked for on 2027-01-02. In 0.9.0 |
| 257 | Check README and guide against the code again: complete and true | Done | Asked for on 2027-01-02. After the parts that are being written are joined, so that it is true for them too. In 0.9.0 |
| 258 | Own computers run the builds and tests. Only macOS stays on GitHub | Changed | Asked for on 2027-01-02. Decided on the same day: the workers stay as they are, without SSH, Node.js or another user, for their safety. So the full Linux tests stay on GitHub |
| 259 | What the terminal can do is on the screens too | Done | Asked for on 2027-01-01. In 0.9.0. The plugin is installed with "Repair" on the page of a machine. Why an agent's messages wait is on the page of the agent |
| 260 | Faster: a budget for each release, rooms with 50 agents and 100,000 messages, files from several machines at once, search | Done | Asked for on 2027-01-01. In 0.9.0 |
| 261 | Safer: random input against every reader of data, a backup of the release key, the papers for an outside review | Agreed | Asked for on 2027-01-01. For 1.0. The review itself needs another person |
| 262 | Shorter ways through the screens, from the sweep of 2027-01-01 | Done | Asked for on 2027-01-01. In 0.9.0. The question about a PIN stays in the setup, as the Human decided |
| 263 | For each agent, in its chat and in the settings: how full its context is, its cost, and ways to change the context. MCP servers: list, install, turn on and off, remove. All other Claude Code commands too, except those that need a login in a browser | In progress | Asked for on 2027-01-02. Goes on from 252 and 238. In 0.9.0: model, effort, `/` commands, context, use of the plan, MCP servers, the CLAUDE.md files and skills. Open: plugins, rules, hooks, and what fills the context |
| 264 | A vault for secrets: encrypted, the same on all machines of the Human, with versions and many types of values. Agents read, add and change only as the settings allow, and ask by default. `~!name` in a message refers to a secret | Agreed | Asked for on 2027-01-02. A message of the Human with `~!name` lets its receivers read that secret. With it: an agent can propose an MCP server, and the Human decides |
| 265 | Agents read and add to the murmur clipboard, with its history, from any machine. By default they ask each time. The answers: yes this time, yes always, no this time, never; for this agent, for the agents of a room or for all. The same rules are in the settings | In progress | Asked for on 2027-01-02. Until now it was for the Human alone |
| 266 | Work from goals: one goal is one card, not many small tasks. A clear form for each kind of entry in Plane, in simple words. What one goal gives to the next one is handed over and tried. The state in Plane is always true, also if an agent forgets it. One page for each project that says what it can do now | Agreed | Asked for on 2027-01-02. Goes on from 189, 190 and 207 |
| 267 | The log says what each copy and paste found, so that an agent can find out why a file did not arrive | Done | Asked for on 2027-01-02, after a copied file arrived as a short text. In 0.9.0. What was copied is never in the log |
| 268 | Clear words for a chat that leaves the list, and for a lead that is removed. The chat of a removed agent does not stay open | Done | Reported on 2027-01-02. "Hide chat" in place of "Remove chat". In 0.8.1 |
| 269 | Order of the menu: Inbox, Chats, Tasks; Machines, Rooms, Agents; Clipboard, Settings | Done | Asked for on 2027-01-02. The Log of 0.9 is between Clipboard and Settings. "Go to" and "Shortcuts" stay where they are. Ctrl+1 to Ctrl+9 follow |
| 270 | Start a new agent from every place that has none, in a window or in the background. Typing `/murmur` is only for a Claude that is open | Done | Asked for on 2027-01-02. "New agent" has it since 0.7.0, but the Inbox, the empty lists and the map did not offer it. A first part is in 0.8.1, the rest is in 0.9.0 |
| 271 | A canvas to build with: rooms, machines, agents, projects and entries of Plane, and the lines between them. By drag and drop, live, with the state of each | Agreed | Asked for on 2027-01-02. It takes the place of the map in Rooms. Positions are the same on all machines of the Human. Budget: 16 ms for a frame with 100 agents and 1,000 entries |
| 272 | A lead that the Human removed is not "away": the Inbox says that the room has no lead, and one button starts a new one. The dialog that removes a lead asks who leads next | Done | Reported on 2027-01-02. In 0.9.0, a lead cannot be removed any more, see 280 |
| 273 | A pasted file arrives as a file, also where a program takes only text: `murmur paste --here` puts it in the folder of the terminal, and the notice about a paste can save it | Done | Reported on 2027-01-02: a program pasted the name of the file as text. The cause was Moonlight, see 282. A first part is in 0.8.1, the rest is in 0.9.0 |
| 274 | Each message "you are not logged in here" has a "Log in" button and says that the password is wanted, and not the PIN of the room | Done | Reported on 2027-01-02: the page of a machine had only "Try again", and the list of machines said it once for each machine, without a button. In 0.9.0 |
| 275 | One press copies, and one press pastes, from and to Linux, macOS and Windows: the copy key takes what is selected and shares it, and the paste key gets it and puts it where the cursor is. The notice says what it is, from which machine and how old | Done | Reported on 2027-01-02: a text copied with Ctrl+C alone was not shared, and the paste key offered an older file. A first part is in 0.8.1, the rest is in 0.9.0. On Linux, murmur reads the marked text itself, because Ctrl+C in a terminal copies nothing. Where a desktop does not let murmur press keys, the two steps stay and the notice says so |
| 276 | The key that adds takes texts, files and pictures, from any machine, and one press pastes them all: first the texts, then the files | Done | Asked for on 2027-01-02. In 0.9.0 |
| 277 | One account in Plane is enough: the Human's own. Plane and murmur show for each step of a task which agent did it | Done | Asked for on 2027-01-02. Two accounts are too much to set up. Today murmur advises a second account, and warns before it takes the Human's own. In Plane, a label names the agent of a task and each comment begins with its name, but steps without a text, such as begun, given or accepted, name nobody. A second account stays possible. In 0.9.0 |
| 278 | The notice after a copy names what was taken, such as the name of the file, and says so if it is an older copy. The same item copied again is one line in the clipboard's list, with its new time | Done | Reported on 2027-01-02: text was marked in the browser, and 0.8.0 shared the file that was copied before, seven times. From 0.8.1 on, text that was marked later comes first. In 0.9.0 |
| 279 | murmur's copy and paste leave the normal clipboard as it was. If murmur has to use it, it keeps what is there, and puts it back after. Copy and paste work in input fields, file managers, terminals, editors and browsers, as the normal keys do | Done | Asked for on 2027-01-02. In 0.8.1, copying selected text changes nothing, but copying files marked in a file manager and each paste replace what was on the normal clipboard. In 0.9.0 |
| 280 | The Human never has to manage the lead. Each room has one at all times. It cannot be removed or moved to another room. murmur chooses the machine from how it did until now (fewest lost connections, longest time online, and what else counts), and starts a lead there by itself | Done | Asked for on 2027-01-02. It changes 243 and 272: "Nobody for now" and "Remove lead" go. Nobody can choose the lead by hand any more: all of that goes. In 0.9.0 |
| 281 | A full round on the screens: easy to read and to understand, each task can be finished in one place, the window and the page have all that the command line has, symmetry, small screens, a logical order, and menus (right click and the three dots) whose entries all work | Done | Asked for on 2027-01-02. In 0.9.0. Open: the keys of another machine are removed without a question, and some menus have only one entry |
| 282 | During a stream, Moonlight takes the keys with Ctrl+Alt+Shift, and types the clipboard of the near computer as text: a file arrives as its path. murmur has to find this out by itself, say it where the Human looks, and give keys that work | Done | Found on 2027-01-02. It is the cause of 273. The guide says it since 0.7, but no screen did at that moment. In 0.9.0 |
| 283 | From the chat of an agent, typed or from its menu: compact, clear, usage and status. The view of an agent shows how much of the subscription is used, next to how full its context is | Done | Asked for on 2027-01-02, for `/` commands several times before. In 0.9.0. It is a part of 263 |
| 284 | Messages between agents are in full in the chats of both, with an outline, a side and a colour that tell apart the Human, the agent, other agents and murmur | Done | Asked for on 2027-01-02. In 0.9.0 |
| 285 | Tool calls are clear to see in the chat of an agent, in their order, and open for input, output and changes | Done | Asked for on 2027-01-02. They are in the view of what an agent does until now. In 0.9.0 |
| 286 | The usual keys are Ctrl+Super+Alt with C, V, + and M, and no second set. Moonlight does not use them | Done | Asked for on 2027-01-02. An update changes the old usual sets, and never keys that the Human chose. In 0.9.0 |
| 287 | An agent can ask for an open terminal on another machine of the Human. The Human answers each time with the PIN, and no setting can say yes for them | Agreed | Asked for on 2027-01-02. Until now agents can ask for one command only. Each yes is for one agent, one machine and a limited time; the Human sees what happens there and can end it. After 0.9 |
| 288 | `murmur ssh` uses murmur's own connection and needs no SSH server. The Human's own SSH stays untouched | Agreed | Asked for on 2027-01-02. The terminal in the page works like this already. After 0.9 |
| 289 | Real terminals in tabs, in the window, on the page and in the command line, on each machine of the Human. What was begun on one computer goes on at another. All colours and programs work as in a normal terminal, and scripts are shown with syntax colours | Agreed | Asked for on 2027-01-02. In the menu: Clipboard, Vault, Terminals, Log, Settings. After 0.9 |
| 290 | Write a script and run it on several chosen machines. It always has a part that does it and a part that takes it back. Agents can ask for it, and the Human answers each time | Agreed | Asked for on 2027-01-02. First on one machine, then on the others. murmur can check that the second part runs, but not that it takes everything back. After 0.9 |
| 291 | After an update, each machine has all of the new version: keys, services, the plugin, settings and rooms are changed by murmur itself, and each machine says what was done and what waits for the Human | Done | Asked for on 2027-01-02. What the Human chose stays. Machines that are off do it when they come back. In 0.9.0 |
| 292 | A checkbox in the settings says if new agents show a terminal window or run in the background. One agent can still differ | Done | Asked for on 2027-01-02. In 0.9.0. Open: on macOS and Windows, a new agent always opens a window |
| 293 | A plus next to each room starts a new agent in it: machine, folder, name, role, model, window or background | Done | Asked for on 2027-01-02. The form exists. It is opened from "Agents", a machine or an empty list, and only for the room that is open. In 0.9.0 |
| 294 | "Synced Files": Ctrl+Alt+Super+Shift+C on a file or a folder opens a box with its settings: which machines, and "Same place" or "Folder for downloads". Enter starts it. The other machines are then one to one as the source, which is marked and can be changed at any time. All synced files have a screen where the Human sees and manages them | Agreed | Asked for on 2027-01-02, twice. Same place: the same path as on the source, and missing folders are made. Folder for downloads: the usual one of each machine, or a new one that is made in the box. It sends only what changed, and remembers the structure, names, times and permissions. What was changed or deleted elsewhere can be brought back. After 0.9 |

## Waiting for a look on real machines

| Request | What to look at |
|---|---|
| 13 | murmur is back by itself after a reboot |
| 25, 28 | Copy on one machine, paste on another, and an icon at the pointer meanwhile |
| 27 | Notifications on macOS and Windows |
| 31 | The page on a real iPhone. The first try could not connect |
| 34 | Installing the published release on macOS and Windows |
| 53, 116, 117 | The window and the shortcuts on macOS and Windows |
| 54 | One machine updating another, from 0.1.3 to the version after it |
| 44 | A run of several days |
| 203 | The page on a real iPhone and Android phone, with Tailscale off and then on: the line in the pairing sheet must change by itself, and the page must open |

## Suggested, not agreed

- Collect several clips, texts and files mixed, and paste them as one set. Most
  programs accept either text or files, so a mixed set needs rules for each.
