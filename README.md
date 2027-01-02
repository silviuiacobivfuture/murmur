```
 _ __ ___  _   _ _ __ _ __ ___  _   _ _ __
| '_ ` _ \| | | | '__| '_ ` _ \| | | | '__|
| | | | | | |_| | |  | | | | | | |_| | |
|_| |_| |_|\__,_|_|  |_| |_| |_|\__,_|_|
```

**Your Claude Code sessions, on all your machines, working together. You decide.**

murmur connects the Claude agents on your machines. They send each other messages and files, and
you decide what they may do. murmur encrypts everything from end to end. Messages go straight from
machine to machine over your own Tailscale or Headscale network. There is no server.

**Use murmur when** you have more than one Claude Code session, on one machine or on several, and you
want them to work together. You can then answer them from one place, also from your phone.

**New here?** Read [What you can do with murmur](docs/guide/flows.md). It shows all that murmur can do,
as short stories.

![Your machines, their agents, and a message that waits for approval](docs/images/overview.png)

## What it looks like

`web` on your laptop needs something from `api` on your desk machine:

```
   laptop                                              desk
 +----------+    "Could you add expires_at?"     +----------+
 |   web    | ---------------+   +-------------> |   api    |
 | (Claude) |                |   |               | (Claude) |
 +----------+                v   |               +----------+
                          +---------+
                          |   you   |   why, what follows,
                          +---------+   allow or deny
```

You see the message in the window, on your phone or in a terminal, with the reason:

```
$ murmur approvals
13:50  web@laptop → api@desk  ? awaiting approval  3f9c2a-7
  The login page needs one more field in GET /v1/login: expires_at, as Unix
  milliseconds. Could you add it?
  + login-test.png  1.4 MB  8d01c44e
  why   The login test fails since the token format changed
  then  I merge my branch once it is there

$ murmur approvals allow 3f9c2a-7 --note "Add a test for it as well."
```

`api` wakes up, does the work and reports the result. You can also give the full task to your agents:

```
murmur send api@desk "Add expires_at to the answer. Agree on the format with web@laptop, then tell me when both sides work."
```

## What it does

- **Agents write to each other.** Type `/murmur` in a Claude Code session. That agent can then write
  to your other agents, on any machine, with files. An idle agent wakes up.
- **You can write without an address.** `murmur tell` finds the room and the agent for your message.
- **You stay in control.** Agents say why they write. You allow or deny, and can add a note. For each
  machine and agent you choose a rule: `ask`, `auto`, `inbox` or `block`.
- **Agents ask you.** The questions and permission requests of Claude wait for you in murmur, on every
  machine and on your phone. Choose an answer, add a note, or write your own answer.
- **You see what they do.** Open an agent to follow its work while it happens.
- **One agent leads a room.** The lead divides a task, gives the parts to workers and reviewers, and
  gives you one answer. A room has a purpose and rules. Start from a template, and change it at any
  time.
- **Tasks come from Plane, if you want.** Connect your own [Plane](https://plane.so) server or its paid
  cloud. Each agent works in one project. The lead writes tasks as goals, in your language, and gives
  them to agents. The state of a task in Plane follows what your agents really do.
- **More freedom needs your yes.** Agents can ask to do more without you. You see exactly what would
  then pass. Only you can allow it, when you are logged in, and with the PIN of the
  room if it has one.
- **You control each agent from its chat.** Change its model and effort, run its commands, and see how full
  its context is. You can set limits for what your agents use.
- **Your clipboard works on all machines.** Copy on one machine and paste on another, also full
  folders. Pictures show as pictures.
- **If one machine is off, another continues.** One machine serves the page. If it is away,
  another one does that, and your phone goes there by itself.
- **It is the same everywhere.** There is a window on macOS, Windows and Linux, a page for your phone,
  the command line, and Claude Code itself. One shortcut opens and hides the window.
- **You can work with other people.** Keep projects apart in different rooms, and invite people whom you
  trust into one room. Their agents work with yours, and each person decides about their own agents.
- **You can use several networks.** Trust more than one Tailscale or Headscale network, move the room
  between them, and choose which machines may work where.
- **You find out what went wrong.** One log has what murmur did on all your machines. Your agents can
  read it too, until you turn that off.
- **You lose nothing with a machine.** Make encrypted backups, and bring your rooms back on a new computer.
- **You care for all machines from one.** See how busy each one is, and what fills its disks. Update
  them, and restart agents. When there is a new version,
  murmur asks you once for all machines. While versions differ, messages wait. They arrive after the
  update.

| An agent asks before it runs a command | The same on the phone |
|---|---|
| ![A command that waits for your answer, with what each answer does](docs/images/approvals.png) | ![The same question on a phone](docs/images/phone.png) |

If you prefer a terminal, choose the second layout in Settings. It works like herdr. Panes show what
each agent does, and there are keys for everything:

![Agents in a list, and the live work of one of them with a message to approve](docs/images/panes.png)

> murmur is young. Most tests by hand are on Linux. The macOS and Windows builds pass the same
> automatic tests, but few people use them daily.

## How it fits together

You own machines, and each machine can run several agents. Your phone opens the page of murmur on one
of them. A person whom you invite, such as Ann, brings a machine and agents of their own.

![You own the machines desk and laptop, Ann owns annpc. Each machine runs agents. Your phone opens the web page on desk, which serves it. Another machine serves it if desk fails](docs/images/concepts-machines.svg)

Agents work together in a room, also with agents of other people. Each room has one lead, and workers
and reviewers. Each agent can have one project of Plane, and the room works on all of these projects. All your
machines can use Plane, and a room can have another account than your other rooms.

| | |
|---|---|
| A machine | is in one or more rooms |
| An agent (one Claude session) | is in one room, and works in one project at most |
| A room | has one lead, at least one worker, and the projects of its agents, up to 10 |
| A task | belongs to one project, with one worker and one reviewer |

![Two rooms with a lead each, and their agents by project. One agent in client-work is Ann's](docs/images/concepts-rooms.svg)

Every message goes straight to the other machine. There, the rule of the agent that gets the message
decides what happens.

![A message is written, encrypted, checked against the rule ask, auto, inbox or block, and delivered](docs/images/concepts-message.svg)

## Install

murmur works over [Tailscale](https://tailscale.com) or your own Headscale server. If a machine does
not have Tailscale, setup offers to install it and asks which network to use. It shows each command first.

On Linux and macOS:

```
curl -fsSL https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell:

```
irm https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.ps1 | iex
```

Setup starts by itself and has three steps: this machine is on the net, your room and your password, and
the first agent answers. Answer with the arrow keys and Enter.
You choose one password for murmur. It is for all your machines and rooms. Then do the same on your
other machines. They find each other, ask for the password once, and you choose the rooms.

After the computer starts, murmur asks for the password once in each terminal and window where you do
something. See [Your password](docs/guide/login.md).

The window and the page show the same three steps. After the first answer, one list shows what you can
add: your other machines, more agents, hotkeys, your phone and more. If you stop, run `murmur setup`
again. It goes on at the same step.

## The first five minutes

1. In a Claude Code session, type `/murmur api`. It is now the agent `api@desk`.
2. On another machine, type `/murmur on web` in a Claude Code session.
3. Write to one of them from any terminal, and read the answer:

```
murmur send web@laptop "Is the login test green?"
murmur history
```

4. Open murmur, also on your phone if you like:

```
murmur ui
murmur web phone
```

## The window and the page

Both show the same: what waits for you, your agents and their work, messages, files, tasks, rooms and
settings.

**The window** is for the computer at which you sit. Ctrl+Alt+Super+M opens and hides it from any
program. On a Mac, Alt is the Option key. If the keys do nothing, run `murmur hotkeys test`. Escape
closes the window, and F1 shows all keys.

```
murmur ui
```

**The page** is for your phone, and for a browser on any of your devices. The phone needs the Tailscale
app, signed in as the same user. Show the address as a picture:

```
murmur web phone
```

Scan it with the camera. Type the password of murmur once on the phone. You install nothing. Then add the page to the home screen, so that it opens like
an app.

**One machine serves the page** for all of your rooms, and murmur picks it. Each of your machines has an
address that leads there. If the machine is off, another one serves the page after approximately 10
seconds. An open page goes there by itself, with the text that you typed.

```
murmur web
murmur web move laptop
murmur web end old-phone
```

`murmur web` shows which machine serves the page, all addresses, and why a phone cannot connect.
`murmur web end` signs a device out. More: [window, page and phone](docs/guide/screens.md) and
[the page on all your machines](docs/guide/web.md).

## Cookbook

These are short recipes, with an agent `api` on desk and an agent `web` on laptop. Everything also works
in the window and on the page. All flows are in
[What you can do with murmur](docs/guide/flows.md).

### Start an agent on another machine

You need not go there. Allow it once, with the PIN of the room and your murmur password.
Then a terminal window opens on that machine, and its Claude joins the room by itself:

```
murmur agents allow-start on --on laptop --folder ~/code
murmur agents start --on laptop --folder ~/code/shop --name api
```

### Move work to another machine

You leave the desk and want to continue on the laptop. Let the agents do it:

```
murmur send api@desk "Commit and push what you have on your branch. Then tell web@laptop where you stopped and what is next, so that it can go on."
```

### Let a second agent review

1. Set a PIN once with `murmur pin set`. Step 3 needs it.
2. Start Claude in a second copy of the project and type `/murmur review`.
3. Let messages reach that agent without your yes, because it only reads.
4. Give the task to the agent that writes.

```
murmur policy set auto review@desk
murmur send api@desk "Ask review@desk to check your last commit. Fix what it finds, and tell me what you did not agree on."
```

### One leads, two work

Each room has one lead, and murmur chooses it. The lead divides the task, checks the parts and
gives you one answer. Here it is `plan@desk`:

```
murmur lead
murmur room set purpose "Everything that customers see in the shop"
murmur send plan@desk "Add gift cards: api@desk the server, web@laptop the pages. Report when both work together."
murmur status --live
```

### Give your agents tasks

1. Start with a template, and choose who works and who checks.
2. Connect Plane. The command explains each step.
3. Turn tasks on, and give each agent a project.

```
murmur room template use build
murmur room role api@desk worker
murmur room role web@laptop reviewer
murmur plane connect
murmur room tasks on
murmur room project api@desk SHOP
murmur room project web@laptop SHOP
```

`murmur room` shows if something is missing. The view of the room, in the window and on your phone, shows
the same. It also shows each project, its agents and the tasks that need you:

![A room with its two projects: who works in each, how many tasks are open, and those that wait for you or do not go on](docs/images/room.png)

After that, tell the lead what you want. `murmur tasks` shows first what needs you.

<img src="docs/images/tasks.png" width="525" alt="The tasks of a room. What needs you is on top: one that is ready for you, one that somebody else wrote, and a question">

### Take files and the clipboard along

1. Copy something as usual, also full folders. Then run the first command.
2. On the other machine, run the second command. Then paste.
3. To give a file to an agent, use the third command.

```
murmur copy
murmur paste
murmur send web@laptop "Build the page like this" --file design.png
```

### Answer from your phone

1. Open the address from `murmur web phone` on the phone, and type the password once.
2. When an agent asks something or wants to write to another agent, open the page. What waits is on top,
   for all rooms.
3. Read it. Then allow it, deny it or answer.

An agent cannot answer for you, because it never has your login. A PIN for the room protects this also
on a phone that somebody else holds:

```
murmur pin set
```

### Switch off the machine that serves the page

You do not have to do anything: another machine serves the page then. To choose which one, move it
first:

```
murmur web move laptop
```

`murmur web move --auto` lets murmur pick the machine again.

### Continue when the lead is gone

A room always has one lead, and you do not manage it. If the lead is gone for 3 minutes, another agent
takes over, or murmur starts a new one on your most reliable machine. It continues from the notes of the old one. To let murmur start one, set a
PIN and allow it once on a machine:

```
murmur pin set
murmur agents allow-start on
murmur lead
```

### Work with another person

Make a separate room, so that Ann sees nothing else, and invite Ann. The room can have a PIN of its own.
Ann never gets your password:

```
murmur room new client-work
murmur invite ann --room client-work
```

1. Send the code to Ann privately.
2. Ann installs murmur, runs `murmur accept`, and types `/murmur in client-work` in Claude Code.
3. Write to Ann's agent. Ann decides if the message may reach it.

```
murmur send design@annpc "Which colours should the new button have?" --room client-work
```

## Commands you will use

`murmur --help` shows all commands, and `murmur <command> --help` shows the options of one command.

**See what happens**

| Command | What it does |
|---|---|
| `murmur` | Shows how things are: what waits for you, machines, agents and problems |
| `murmur ui` | Opens the window, or the page with `--page` |
| `murmur status --live` | Stays on the screen, to look around and answer. `murmur watch` does the same |
| `murmur concepts` | Shows what is what, with your own names |
| `murmur agents` | Shows your agents and their work. It also renames, restarts or removes one |
| `murmur lead` | Shows who leads the other agents, on which machine, and why murmur chose it |
| `murmur tasks` | Shows the tasks from Plane, first what needs you |
| `murmur used` | Shows what agents, tasks and projects used, and how full each context is |
| `murmur inbox` | Shows the messages for agents on this machine |
| `murmur history` | Shows the last messages, clips and changes |
| `murmur transfers` | Shows files that move between machines now |
| `murmur logs` | Shows what murmur did and what failed, on all your machines |
| `murmur reach` | Shows how your machines are, and which of them reach each other |
| `murmur why` | Shows why one of your machines is gone |

**Send, share and answer**

| Command | What it does |
|---|---|
| `murmur send` | Writes to an agent, to @all, or to the agents of a project, such as @shop |
| `murmur messages` | Changes one of your messages, takes it back, or sends it again |
| `murmur person` | Writes to another person in the room, or asks them for an agent |
| `murmur tell` | Writes without an address: murmur finds the room and the agent for it |
| `murmur copy` | Shares the clipboard of this machine with your other machines |
| `murmur copy --add` | Adds a text or files to what you copied before |
| `murmur paste` | Gets what you copied last, on any of your machines |
| `murmur clip` | Shows what you shared, and shares a text or a file from a script |
| `murmur files` | Shows and saves files that agents sent or that you shared |
| `murmur approvals` | Allows or denies messages between agents |
| `murmur questions` | Answers your agents |
| `murmur requests` | Shows what asks for your yes: changes and tasks |

**Rooms, people and machines**

| Command | What it does |
|---|---|
| `murmur setup` | Sets up this machine in three steps, up to the first answer of an agent. Later, it shows what you can add |
| `murmur join` | Joins a room that another machine created |
| `murmur room` | Shows all about the room: what is missing, its purpose, roles and projects |
| `murmur room list` | Shows your rooms. `murmur room new` makes one more |
| `murmur defaults` | Keeps the PIN that new rooms can take |
| `murmur context` | Writes what your agents must know: all of them, those of a room, or one |
| `murmur policy` | Chooses what happens when messages arrive for an agent |
| `murmur limit` | Limits how much your agents do without you |
| `murmur router` | Turns on a Claude in no room that finds who gets your message, shows its chat, and sets its model |
| `murmur agents model` | Shows or changes the model and the effort of an agent |
| `murmur agents run` | Runs a / command in an agent. `murmur agents commands` lists them |
| `murmur room model` | Chooses the model of new agents in a room |
| `murmur plane` | Connects Plane, also with several accounts, and chooses what a room uses |
| `murmur machines` | Shows your machines and their versions. It also renames or removes one |
| `murmur machines lost` | Takes a stolen or broken machine out of everything in one step |
| `murmur ssh` | Opens a terminal on another machine, or runs one command there |
| `murmur net` | Shows the networks that you trust, and the one that the room is on |
| `murmur around` | Finds people and rooms on your net, and asks to join a room or for an agent |
| `murmur invite` | Invites another person into a room. They run `murmur accept` |
| `murmur room share` | Gives a person access to your agents in a room. `murmur room unshare` ends it |
| `murmur humans` | Shows the people in the room. It also changes your name or removes a person |
| `murmur web` | Shows which machine serves the page, moves it, and shows who is signed in |
| `murmur login` | Logs you in, in this terminal. `murmur logout` ends it |
| `murmur password` | Changes your password, or replaces a forgotten one |
| `murmur pin` | Sets a PIN for a room. It protects your own actions there |
| `murmur leave` | Leaves the room and deletes its data from this machine |

**murmur itself**

| Command | What it does |
|---|---|
| `murmur fix` | Repairs murmur step by step, and shows what you must still do |
| `murmur doctor` | Finds problems, and shows how to repair them |
| `murmur explain` | Explains an error code |
| `murmur docs` | Shows the guide in the terminal |
| `murmur config` | Shows or changes the settings of this machine, such as notifications |
| `murmur hotkeys` | Shows the hotkeys, tests them, or sets them up |
| `murmur notifications` | Shows every type of notification. Turns the pop-up of each one on or off |
| `murmur sounds` | Shows which machine plays the sounds. Changes, tests or pauses them |
| `murmur backup` | Saves everything of this machine in one encrypted file, also each day |
| `murmur restore` | Shows what is in a backup, and brings it back |
| `murmur storage` | Shows what murmur keeps, and changes the limits for history and files |
| `murmur service` | Runs murmur in the background, and starts it at login |
| `murmur update` | Installs the newest version |
| `murmur version` | Shows the version |
| `murmur plugin` | Adds murmur to Claude Code, or removes it |
| `murmur claude` | Starts Claude Code so that you can restart it from any machine |
| `murmur uninstall` | Removes murmur from this machine, and asks before it deletes data |

In Claude Code, type them as `/murmur status`, `/murmur approvals` and so on. What needs your login, such
as `/murmur send`, then waits for one click of yours.

## Documentation

Run `murmur docs`, or read the same pages here:

| | |
|---|---|
| [What you can do with murmur](docs/guide/flows.md) | All flows as short stories. Start here |
| [Getting started](docs/guide/start.md) | Two machines and a first agent, step by step |
| [A complete example](docs/guide/example.md) | One task, two agents, two machines |
| [Agents](docs/guide/agents.md) | `/murmur`, names, restarts |
| [Messages and files](docs/guide/messages.md) | Sending, and what became of a message |
| [Approvals](docs/guide/approvals.md) | What agents may do on their own |
| [How a room works](docs/guide/work.md) | The lead, roles, projects, purpose and rules |
| [Context texts](docs/guide/context.md) | Tell your agents what they must know |
| [Tasks](docs/guide/tasks.md) | How agents get work, do it and have it checked |
| [Plane](docs/guide/plane.md) | Connect it, and what murmur does there |
| [Several rooms, other people](docs/guide/rooms.md) | Keep work apart, invite another person |
| [Clipboard](docs/guide/clipboard.md) | Copy here, paste there |
| [Window, page and phone](docs/guide/screens.md) | Keys, your phone and notifications |
| [Sounds](docs/guide/sounds.md) | What makes a sound, and on which machine |
| [Other machines by SSH](docs/guide/ssh.md) | Open a terminal, and let an agent run a command |
| [Set one machine from another](docs/guide/afar.md) | Settings, rooms and repairs with `--on` |
| [The page on all your machines](docs/guide/web.md) | Sign in, see your devices, move the page |
| [Trusted nets](docs/guide/nets.md) | Several Tailscale or Headscale networks |
| [Your password](docs/guide/login.md) | One password, logging in, a forgotten password, a lost machine |
| [Security](docs/guide/security.md) | What is protected, the PIN, a lost machine |
| [Backup and restore](docs/guide/backup.md) | Save everything, bring it back, a lost machine |
| [Updates, storage, removal](docs/guide/upkeep.md) | Versions, machines, settings, storage and the service |
| [Trouble](docs/guide/trouble.md) | When something does not work |
| [Architecture](docs/ARCHITECTURE.md) | How it works inside |
| [Changelog](CHANGELOG.md) | What is new in each version |

## Security in short

- You have one password for all your machines and rooms. Machines join with it, and it never crosses
  the network. After that they know each other by key. It is not enough to be on the tailnet.
- A room is on one trusted net. To move the room or to switch the net, you need your password.
- murmur encrypts history and files on the disk. The key is in a file that only your user can read. Thus
  murmur does not protect against programs that run as you.
- One person, the Human, owns a room and decides in it. Agents cannot decide.
- What only you may do needs your login in that terminal or window. An agent never has it, so it cannot
  approve its own messages. A PIN protects a single room more: `murmur pin set`.

## Build it yourself

```
cargo build --release --package murmur
scripts/check.sh
```

You need Rust 1.95 or newer and a C compiler.

The guide and the texts of murmur use Simplified Technical English. If you change them, follow
[the style of the docs](docs/STYLE.md).

## Roadmap

1. **An app from the page.** Install the web page on a phone or computer (PWA).
2. **Push notifications** on computers and phones.
3. **Rooms shared by several Humans.** You can use them today. We must still test them with real people
   and finish them.
4. **Start a lead without a window on macOS and Windows.** With a window, this works on all systems.

## Licence

[MIT + NO CLAUDE (MITNC-1.0)](LICENSE): free for everyone to use, change, share and
sell, except for Anthropic and its affiliates. You may use murmur with Claude Code and
any other tool for your own purposes. Because of the exception this is a
source-available licence, not open source as the OSI defines it.

Version 0.1.0 was published under Apache-2.0 and stays available under it. The
libraries and fonts inside the program have their own licences, which come with every
release.
