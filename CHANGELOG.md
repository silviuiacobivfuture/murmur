# What is new in each version

The newest version is first. The files to download are on the page of each
[release](https://github.com/silviuiacobivfuture/murmur/releases).

To update, run `murmur update --everywhere` on one machine. Machines with different versions stay
connected, but messages wait. They arrive after the update.

Old words: before 0.4.0, a room was called a session, and the lead was called the orchestrator. Teams
ended with 0.5.0.

## 0.9.0 (unreleased)

### New

- murmur always chooses the lead of each room, and its machine. If the lead is gone for 3 minutes, another agent leads, or murmur starts a new one. You do not choose, move or remove a lead any more. Read: murmur docs work
- No machine is special any more. Each of your machines can serve the web page and use Plane. If the machine with the page goes off, another one serves it. To sign in, you need only your password. Each new device gives you a notice. Read: murmur docs web
- One log of all your machines, also of one that stopped. "Why" and "What to do" are beside each event. Your agents can read it, until you turn that off: murmur logs, murmur reach, murmur why
- Change the model and the effort of an agent, run its / commands, and begin a new conversation, from any machine and the phone. See its context and the use of your plan. Change its MCP servers and its CLAUDE.md files, and see its skills. Read: murmur docs agents
- Backups: one encrypted file with your rooms and settings, also each day. Bring it back on a new computer: murmur backup, murmur restore
- Take a lost machine out of everything in one step: murmur machines lost
- Write to other people in your rooms, and ask them for an agent. Find people and rooms on your net, and ask to join: murmur person, murmur around
- The router: a Claude in no room that finds the room and the agent for your message. It is off until you turn it on: murmur router
- Limits for agents, off until you set them: how many work, for how long, and how much of your plan they use. See what they used: murmur limit, murmur used
- Plane with one account, your own. Plane and murmur show which agent did each step. You can have several accounts, and one for each room. Read: murmur docs plane
- Tasks have due dates, phases, a priority and the time that they used. You set when agents test, and can turn each check on or off, or let a task pass it once. Read: murmur docs tasks
- murmur can show its notifications in boxes of its own, at the place that you choose. A card shows the progress of files: murmur notifications style murmur
- Collect texts, pictures and files from several machines, and paste all of them with one press: murmur copy --add
- The keys for copy and paste also work on the computer that Moonlight shows. Read: murmur docs clipboard
- One list of nets for all rooms. Move a room with its machines to another net, and back: murmur net
- Search in all rooms at once: messages, tasks and files.

### Better

- Setup has three steps, and ends with the first answer of an agent. It can install Tailscale and choose the net, after your yes.
- One press copies and one press pastes on macOS, Windows and sway too, and not only with X11. On GNOME, KDE and COSMIC with Wayland, you still press Ctrl+C or Ctrl+V.
- After the keys of murmur, your normal clipboard is as it was before.
- The notification after a copy names what was copied, and says if you copied it earlier.
- The usual keys are Ctrl+Alt+Super with C, +, V and M on all systems. There is no second set.
- Chats shows messages between agents in full, and each step of an agent with its input, output and changes. Each agent has its own colour.
- Only the lead and you write tasks. Other agents propose them.
- Change a message, take it back or send it again in the terminal too: murmur messages
- murmur says why an agent does not answer.
- A rule can end at a time that you set. Templates also hold settings, and a new room can begin with one.
- A plus next to each room starts a new agent in it. You choose if new agents get a terminal window.
- After an update, each machine changes its own keys, services and plugin. It shows what was done, and what you must do.
- Large files come from several machines at the same time.
- The layout "herdr" has all views and actions of the usual layout.

### Corrected

- If nothing was marked, murmur shared an older copy and did not say it. Now the notification says "Shared again" and how old the copy is.
- On Linux with X11, a large picture from some programs, for example xclip, was not copied.
- The same thing copied several times was several lines in Clipboard. Now it is one line with the last time.
- A paste replaced what was on your normal clipboard.
- The list of machines said "not logged in" once for each machine, without a button. Now it has one "Log in".
- A step of a task in Plane without a text did not say which agent did it.
- On Windows, the Explorer did not always see pasted files.
- On the page, menus in a dialog did not work.

### Update

- Update all of your machines: murmur update --everywhere. Machines with different versions stay connected, but messages wait until they have the same version.
- Your old usual keys change to the new ones. Keys that you chose yourself stay. murmur tells you once.
- The present lead stays. From then on, murmur chooses each new one.
- If you go back to 0.8, rooms on that machine lose the connection to Plane. Type the key again there, or update again.

## 0.8.1 (2027-01-02)

### New

- One press copies and one press pastes, on Linux with X11. Mark a text, also in a terminal, and press the copy key of murmur. On the other machine, click where it has to go, and press the paste key of murmur.
- "murmur paste --here" puts copied files into the folder of your terminal.
- "New agent" is now in each place that has no agent: in the Inbox, in Chats, on the map and in the search. You choose the machine, the folder, and a window or the background.

### Better

- Each message "you are not logged in here" in the window has a button "Log in", and says that it wants your murmur password, and not a PIN.
- "Hide chat" replaces "Remove chat", and says what it does.
- The chat of an agent that you remove closes.
- Before you remove the lead, murmur says that the room then has no lead, and where you choose the next one.
- The list at the left has a new order: Inbox, Chats, Tasks - Machines, Rooms, Agents - Clipboard, Settings. The number keys follow it.

## 0.8.0 (2027-01-02)

### New

- The Inbox replaces Home. It has all that waits for your answer, in clear groups: questions of Claude with their real choices, permissions, messages between agents, tasks and changes. Each answer goes to its own room.
- Share one room with another person, at one of three levels: view only, view and answer, or full access. You both get a notice, you see what they did, and you can end it at any time. Read: murmur docs rooms
- Look at every file in the chat: Markdown, pictures, PDF, tables and code. You can change text files and send them back as a new file.
- murmur changes the net by itself when it opens a room of another net, and back.
- Move an agent to any of your rooms, also to one that its machine is not in yet.

### Better

- Chats shows for each agent its machine, room, roles, project and what it does now. The right click opens a menu. Removed agents are behind one line.
- "Whole room" and "Project" in Chats say who gets a message to several agents.
- An agent and its Claude conversation have the same name. If you change one, the other follows.
- A click on an agent opens its settings. Its chat and its work are beside that.
- The steps of the setup are easy to tell apart, and it says what a PIN gives you beside the password.
- If a file stops, murmur says why and what to do.
- After "murmur password forgot", the new password counts on every machine. Before, a machine that heard of it later could refuse it.
- The guide, the README and the help texts are checked against the program.

## 0.7.1 (2027-01-01)

### New

- Paste a picture into a message, such as a copied part of the screen, in the window and on the page. A very long text becomes a file, and one press puts it back in the message.
- Each file of a message that you write has a card with its picture, name, kind and size. Press it to see it large. If it cannot be sent, the card says why.
- Each type of notification has its own switch for the pop-up and its own sound. See them all: murmur notifications

### Better

- The view "Messages" is called "Chats", and the menu has a clear order: Home, Chats, Tasks, Agents, then Rooms and Machines, then Clipboard and Settings. Ctrl+1 to Ctrl+8 follow this order.
- The settings have six tabs, and a field that finds a setting by a word.
- Messages about a hot machine are clear now: which part, how hot, its limit, and what to do. One hot processor gives one message.
- If you press the shortcut twice because the window opens slowly, the window stays open.

### Update

- If you come from a version before 0.7.0: the password of your room is now your murmur password. Read: murmur docs login

## 0.7.0 (2027-01-01)

### New

- One password for you, on all your machines and in all your rooms. Log in once after each start of the computer: murmur login
- Tasks with Plane on the screens: what needs you, what waits and why, goals, checks and the proof for each point. You choose how strict each project is, or turn all of it off: murmur tasks
- Everything about each of your machines, from any other one and from the phone: load, heat, what fills the disk, settings, agents and a terminal: murmur ssh
- Sounds for messages and requests. Only one machine plays each of them: murmur sounds
- A live map of rooms, machines and agents. Drag an agent into another room.
- Almost everything that the terminal can do is in the window and on the page too.

### Better

- One press of the shortcut opens the window on GNOME and older Pop!_OS, also from another workspace.
- Copy and paste during a Moonlight stream: use Super+Alt+Shift with C and V, and turn on "Capture system keyboard shortcuts" in Moonlight.
- The page on the phone says what is missing before it fails.

### Update

- The password of your room is now your murmur password. What changes for you: murmur docs login
- A script that changes something in murmur needs --password-stdin now.
- To let your other machines change settings, run once: murmur machines allow on --on-all

## 0.6.0 (2026-12-31)

### New

- Write without an address. murmur finds the room and the agent for your message and sends your own words. If it is not sure, it asks you who gets it.
- In the window and on the page it is under New message: "Let murmur choose". In a terminal: murmur tell "The search page is slow"
- It chooses among your agents in all rooms of the machine where you write. A small Claude there does it, with your Claude Code login, in a few seconds. It uses a little of your plan.
- To see who gets a message before every one, use the settings or: murmur router always
- The guide is new, in simple English, and has every command. Start with all flows as short stories: murmur docs flows

### If you come from 0.4 or older

- Teams are gone. Each room has one lead, workers and reviewers, and each agent works in one project at a time. What a team had goes to its room by itself. Use murmur room to see all of it.
- A default password and PIN for new rooms: murmur defaults

## 0.5.0 (2026-12-30)

### New

- Rooms without teams. A room has one lead, workers and reviewers, a purpose, rules and one approval setting between its agents. The lead and one worker are enough to begin, and murmur says what is missing.
- Each agent works in one project of Plane at a time. A room works on all projects that its agents have, so one room can have several.
- The page of a room shows all of it: whether it is ready, its agents by project, their tasks, machines and people. The page of an agent shows its roles, project, task, folder, and who reaches it without asking you.
- Home also shows what does not go on: stuck tasks, machines that are off or outdated, and rooms that lack somebody.
- A default password and a default PIN for new rooms, under Settings or with: murmur defaults
- After you create a room, murmur asks which agents take part, and which one leads.
- Write to all agents with @all, and to those of a project with its key, such as @shop.

### Changed

- What a team had goes to its room by itself: texts, language, roles, projects and tasks. Nothing passes without you more easily than before. An agent that worked in several projects has none afterwards: choose one for it.
- murmur teams is gone. Use murmur room, which has all of it.
- The lead may move agents between projects that the room already has. A new project needs your yes and your PIN.
- The old commands from 0.3, with session and orchestrator, are gone.
- The skill of agents for tasks is now called murmur:asdlc.

### Fixed

- An agent that finishes just while murmur restarts, for example during an update, is still woken by the next message.
- An agent that a message woke is now reminded too if it ends its turn with its task still open.
- Answering a question of an agent in the terminal no longer shows an error.

## 0.4.0 (2026-12-29)

### New

- Teams know their work. A team has a purpose, rules, workers and reviewers, and approval settings of its own. Start from a template, and change everything in the window, on the page or in a terminal.
- Tasks through Plane, on your own server or its paid cloud. The agent that leads writes tasks as goals, in your language, and gives them out. Their state in Plane follows what your agents do. Off unless you turn it on.
- Agents can ask for more freedom. You see exactly what would then pass without you, and only you can allow it.
- Rooms on the screen: create, join, rename and leave them, with password, PIN and networks.
- Rename rooms and agents from anywhere, and remove a single conversation.
- murmur asks you when there is a new version, once for all your machines. You can turn that off.

### Changed

- A session is now called a room, and the orchestrator is the lead. The old commands go on working. Only the agent that leads can be called lead.
- Letting more pass without asking you now needs a PIN. Set one with: murmur pin set
- Only you start updates. An agent can look whether there is one, and no more.
- No agent, machine or team can be called murmur or human.
- Machines with different versions no longer work together. You get one entry with the version of every machine and "Update all". Messages wait, and arrive after the update.

### Fixed

- A message is never counted as delivered before Claude got it.
- A machine that was removed always learns of it.
- A new lead starts also while murmur wakes another Claude.
- A window that takes over from another one always answers the shortcut.
- On Windows too, a Claude that was killed is shown as closed. This needs Claude Code 2.1.214 or newer.
- An invitation still works if the connection broke while somebody accepted it.

### Update

- Update all machines before you connect Plane.

## 0.3.2 (2026-12-29)

### Fixed

- **A Claude without a terminal starts at once.** In 0.3.1, a Claude that was an agent in murmur and was continued with `claude -p`, or by a program that runs Claude in the background of its own window, could wait at its start until a message arrived. Claude in a terminal was not affected.

### From 0.3.1

- A closed Claude is shown as closed, and messages to it say that they wait until it is opened. On Windows, a Claude that was killed can still look open.
- Removed agents are no longer among your conversations. Their messages are behind one line, "Removed agents".

## 0.3.1 (2026-12-29)

> **Use 0.3.2 instead.** In this version, a Claude that is an agent in murmur and is continued without a terminal, as with `claude -p`, can hang at its start.

### Fixed

- **A closed Claude is shown as closed.** Before, one that was killed or whose terminal was closed could stay "idle" or "working" for good. A message to it now says "Waits until Claude is opened", and arrives when you open it again. On Windows, a Claude that was killed can still look open.
- **Removed agents are no longer among your conversations.** Their messages stay readable behind one line, "Removed agents".

### Update

- A Claude that is open during the update is followed fully from its next prompt.

## 0.3.0 (2026-12-28)

### New

- **Claude's questions in murmur.** When Claude asks you something or needs permission, answer it in the window, on your phone or in the terminal: choose options, add a note, or write your own answer.
- **Home** shows what waits for you in all sessions, in one list.
- **See an agent's work** as it happens, with its messages and tool calls to open.
- **A second layout that works like herdr**, with panes, tabs and its keys. Choose it under Settings.
- **A new design** for the window and the page, the same in both, with stronger keys, and faster.
- **A floating window**, the usual form on a Mac. Escape closes it.
- **Setup and status in the terminal** lead through each step and explain what is what.
- **When your main machine is off**, another one serves the page by itself, and phones follow it. To move the role for good, confirm it on both machines or once on the page. See `murmur main`.
- **An orchestrator for each session.** On Linux, murmur can start one for you: `murmur agents orchestrator --start`.

### Security

- The first PIN of a session now needs the session password.
- To change the session password, you need the present one.
- Without a PIN, a phone can only be paired on the machine that serves the page.
- With a PIN, an open page locks after 10 minutes without you.

If you have no PIN yet, set one: `murmur pin set`.

### Update

- Claude Code sessions that are open keep the old murmur until they are restarted.

## 0.2.2 (2026-12-28)

### Fixed

- On a Mac, `murmur setup` can read the password when the installer starts it.
- A damaged message on D-Bus can no longer cut murmur off from the desktop (RUSTSEC-2026-0724).
- The README shows how machines, sessions, teams and people fit together.

## 0.2.1 (2026-12-26)

### Fixed

- murmur starts again at once on Windows.
- A session that you left does not come back if murmur ends directly after that.
- murmur connects again when the daemon ends a connection at its very beginning. macOS showed this as an error.

## 0.2.0 (2026-12-26)

This version had no release of its own. Its changes came with 0.2.1.

### New

- A machine can be in several sessions, and you can invite other people. Each person decides about their own machines and agents.
- The clipboard belongs to the person. It copies folders, collects files, and continues a paste that was interrupted.
- The window and the shortcuts work on macOS, Windows, X11 and Wayland.
- `murmur fix` repairs what is broken and says what is left to do.
- murmur offers the Claude Code plugin whichever way a machine joins. Every screen says how an agent joins.

### Better

- The window and the page remember the session, the page and the conversation.
- An invitation and a new team say what comes next, and what the other person will see.

## 0.1.6 (2026-12-25)

### Better

- Setup finds what keeps a Mac from being found, and offers to repair it. It names the computers that did not answer, and can look again.

## 0.1.5 (2026-12-25)

### Fixed

- The background service can use the Tailscale app on macOS.
- Setup does not create a session after a failed search without asking you.
- Nothing stays behind when you remove a phone while it sends a file.

## 0.1.4 (2026-12-25)

This version had no release of its own. Its changes came with 0.1.5.

### New

- Setup can install Tailscale and choose its network, after you say yes.
- Each session has a trusted net. You can see and change the nets in the window and on the page.
- Small pictures of files, and limits for files that you can set.
- `murmur uninstall` and `murmur version`.

### Better

- Each entry goes to each machine only once. Phones load less.

### Fixed

- A search for a machine with two addresses did not end while another machine was away.
- On Windows, a client refuses a daemon that belongs to another account.

## 0.1.3 (2026-12-25)

### New

- A guide: `murmur docs`. A new README, and a new licence: MIT + NO CLAUDE 1.0.

### Fixed

- Old messages do not arrive again when a machine starts.

### Security

- A message from another agent cannot imitate text of Claude Code or murmur, also not with invisible characters.
- A client refuses a daemon that belongs to another user.
- A file name from another machine stays inside the folder for pasted files.

## 0.1.2 (2026-12-25)

This version had no release of its own. Its changes came with 0.1.3.

### New

- Update machines, restart agents and see subagents from anywhere.
- The web page looks and works like the window.
- Run every murmur command inside Claude Code with `/murmur`.
- Agents say why they send a message and what follows. You can add a note to a decision, answer questions, and choose the orchestrator.

### Fixed

- An agent could stop listening for messages after one wait ended.

### Security

- Other accounts on a computer cannot read the code that pairs a phone.
- An answer to an agent cannot give it a permission that you did not give.

## 0.1.1 (2026-12-25)

This version had no release of its own. Its changes came with 0.1.3.

### Better

- What an agent answers you appears in that conversation on every machine.
- You can answer a message that waits for approval on every page of the window, and on the message itself.
- Agents know who their teammates are.
- Setup explains each step, and suggests hotkeys that nothing else uses.

### Changed

- Prompts and replies are no longer shared as an agent's activity.

### Fixed

- Large files that nobody read could hold up messages.

## 0.1.0 (2026-12-24)

The first version: messages and files between Claude agents on several machines, and a shared clipboard, encrypted and without a server in between. With a window, a web page and a command line.
