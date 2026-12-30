```
 _ __ ___  _   _ _ __ _ __ ___  _   _ _ __
| '_ ` _ \| | | | '__| '_ ` _ \| | | | '__|
| | | | | | |_| | |  | | | | | | |_| | |
|_| |_| |_|\__,_|_|  |_| |_| |_|\__,_|_|
```

**Your Claude Code sessions, on all your machines, working together. You decide.**

murmur lets Claude agents send each other messages and files, across machines, with
you in between. Everything is end-to-end encrypted and goes straight from machine to
machine over your own Tailscale or Headscale network. There is no server.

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

You see it in the window, on your phone or in a terminal, with the reason:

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

`api` wakes up, does it and reports back. Or give them the whole task, and let them
sort it out without asking you each time:

```
murmur send api@desk "Add expires_at to the answer. Agree on the format with web@laptop, then tell me when both sides work."
```

## What it does

- **Agents talk to each other.** Type `/murmur` in a Claude Code session and it can
  write to your other agents, on any machine, with files. An idle agent wakes up.
- **You stay in control.** Agents say why they write, and you allow or deny, with a
  note if you like. Choose `ask`, `auto`, `inbox` or `block` for each machine and agent.
- **They ask you.** Claude's own questions and permission requests wait for you in murmur,
  on every machine and on your phone. Choose an answer, add a note, or write your own.
- **See what they do.** Open an agent to follow its work as it happens.
- **Rooms with one agent that leads.** The lead splits a task, hands out the parts and
  gives you one answer. A room has a purpose, rules, and workers and reviewers. Start from a
  template, and change everything whenever you like.
- **Tasks through Plane, if you want.** Connect your own [Plane](https://plane.so) server or
  its paid cloud. Each agent works in one project, and a room on as many as its agents have.
  The lead writes tasks as goals, in your language, and gives them out. Their state in Plane
  follows what your agents really do.
- **More freedom needs your yes.** Agents can ask to do more without you. You see exactly
  what would then pass, and only you can allow it, with your PIN.
- **Your clipboard follows you.** Copy on one machine, paste on another, whole folders too. Pictures show
  as pictures.
- **One machine off? Another goes on.** Your main machine serves the page. If it is away,
  another one stands in, and your phone finds it.
- **Everywhere the same.** A window on macOS, Windows and Linux, your phone, the
  command line, and Claude Code itself. One shortcut opens and hides it. On a Mac, the
  window floats in the middle of the screen.
- **Work with colleagues.** Keep projects apart in rooms of their own, and invite people you
  trust into one. Their agents work with yours, and each of you decides about your own.
- **Several networks.** Trust more than one Tailscale or Headscale network, move the
  room between them, and choose which machines may work where.
- **Look after all machines from one.** Update them, and restart agents. murmur asks you when
  there is a new version, and once for all machines. While versions differ, messages wait and
  arrive after the update.

| An agent asks before it runs a command | The same on the phone |
|---|---|
| ![A command that waits for your answer, with what each answer does](docs/images/approvals.png) | ![The same question on a phone](docs/images/phone.png) |

Prefer a terminal? Settings has a second layout that works like herdr, with panes that
show what each agent is doing, and keys for everything:

![Agents in a list, and the live work of one of them with a message to approve](docs/images/panes.png)

> murmur is young. It is tested most on Linux. The macOS and Windows builds pass the
> same automatic tests, but have seen little daily use.

## How it fits together

You own machines, and each of them can run several agents. Your phone opens murmur's
page on one of them. Somebody you invite, such as Ann, brings a machine and agents of
her own.

![You own the machines desk and laptop, Ann owns annpc. Each machine runs agents. Your phone opens the web page on desk, the main machine. Another one replaces it if it fails](docs/images/concepts-machines.svg)

Agents work together in a room, also with agents of other people. Each room has one lead, and
workers and reviewers. Each of them can have one project of Plane, and the room works on all of
those.

| | |
|---|---|
| A machine | is in one or more rooms |
| An agent (one Claude session) | is in one room, and works in one project at most |
| A room | has one lead, at least one worker, and the projects of its agents, up to 10 |
| A task | belongs to one project, with one worker and one reviewer |

![Two rooms with a lead each, and their agents by project. One agent in client-work is Ann's](docs/images/concepts-rooms.svg)

Every message goes straight to the other machine, and the rule of the agent that should
get it decides what happens there.

![A message is written, encrypted, checked against the rule ask, auto, inbox or block, and delivered](docs/images/concepts-message.svg)

## Install

murmur works over [Tailscale](https://tailscale.com) or your own Headscale server. If a
machine does not have Tailscale yet, setup offers to install it and asks which network to
use. On Linux and macOS:

```
curl -fsSL https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell:

```
irm https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.ps1 | iex
```

Setup starts by itself, explains each step, and creates a room. Answer with the arrow
keys and Enter. Do the same on your other machines: they find the room and ask for its
password, once.

## The first five minutes

1. In a Claude Code session, type `/murmur api`. It is now the agent `api@desk`.
2. On another machine, type `/murmur on web` in a Claude Code session.
3. Write to one of them from any terminal, and read the answer:

```
murmur send web@laptop "Is the login test green?"
murmur history
```

4. Open murmur, and pair your phone if you like:

```
murmur ui
murmur web pair
```

## The window and the page

Both show the same: what waits for you, your agents and their work, messages, files, tasks,
rooms and settings.

**The window** is for the computer you sit at. Ctrl+Alt+Shift+M opens and hides it from any
program (on a Mac, Alt is Option). If the key does nothing, run `murmur hotkeys install`.
Escape closes it, and F1 lists all keys.

```
murmur ui
```

**The page** is for your phone, and for a browser on any of your devices. The phone needs
the Tailscale app, signed in as the same user. Pair it once:

```
murmur web pair
```

Scan the code with the camera and confirm. Then add the page to the home screen, so that it
opens like an app.

**One machine serves the page:** your main one, for all of your rooms, however many there
are. Best is the one that is on the most. If it is off for 2 minutes, another machine takes
over, and the phone follows by itself.

```
murmur main
murmur web
murmur web revoke old-phone
```

`murmur main` shows which machine it is, and the address. `murmur web` finds out why a
phone cannot connect. More: [window, page and phone](docs/guide/screens.md) and
[the main machine](docs/guide/main.md).

## Cookbook

Short recipes, with an agent `api` on desk and `web` on laptop. Everything also works in the
window and on the page.

### Hand work over to another machine

You leave the desk and want to go on with the laptop. Let the agents do it:

```
murmur send api@desk "Commit and push what you have on your branch. Then tell web@laptop where you stopped and what is next, so that it can go on."
```

### Let a second agent review

Start Claude in a second copy of the project and type `/murmur review`. It only reads, so
let messages reach it without asking you. That needs your PIN, which `murmur pin set` sets
once. Then give the task to the one who writes:

```
murmur policy set auto review@desk
murmur send api@desk "Ask review@desk to check your last commit. Fix what it finds, and tell me what you did not agree on."
```

### One leads, two work

Choose who leads. It splits the task, checks the parts and gives you one answer:

```
murmur lead plan@desk
murmur room set purpose "Everything that customers see in the shop"
murmur send plan@desk "Add gift cards: api@desk the server, web@laptop the pages. Report when both work together."
murmur status --live
```

### Give your agents tasks

Start with a template, and say who works and who checks. Then connect Plane, which explains
each step, and give the agents a project:

```
murmur room template use build
murmur room role api@desk worker
murmur room role web@laptop reviewer
murmur plane connect
murmur room tasks on
murmur room project api@desk SHOP
murmur room project web@laptop SHOP
```

`murmur room` shows whether anything is missing. So does the page of the room in the window
and on your phone, with each project, its agents and the tasks that need you:

![A room with its two projects: who works in each, how many tasks are open, and those that wait for you or do not go on](docs/images/room.png)

From then on, tell the lead what you want. `murmur tasks` shows what needs you first.

<img src="docs/images/tasks.png" width="525" alt="The tasks of a room. What needs you is on top: one that is ready for you, one that somebody else wrote, and a question">

### Take files and the clipboard along

Copy something as usual, also whole folders, and run the first line. Run the second one on
the other machine, and paste. The third gives a file to an agent:

```
murmur copy
murmur paste
murmur send web@laptop "Build the page like this" --file design.png
```

### Answer from your phone

Pair it once with `murmur web pair`. When an agent asks something or wants to write to
another one, open the page: what waits is on top, for all rooms. Read it, and allow it
or answer. If your agents run commands without asking you, protect this with a PIN:

```
murmur pin set
```

### Switch the main machine off

First let another one take the page. This only asks:

```
murmur main laptop
```

Accept it once on your phone. Or accept it on both machines, in the window or like this:

```
murmur requests
murmur requests accept 3f9c2a-7
```

`murmur main` shows when it is done. If you forget all this, another machine stands in after
2 minutes.

### Go on when the lead is gone

Its Claude ended, and murmur asks you what to do. Let a new one start, with a summary of
the open work. This works on Linux so far, and needs a PIN. Allow it once on the machine
where it starts:

```
murmur agents allow-start on
murmur lead --start desk
```

### Work with a colleague

Make a room of its own, so that Ann sees nothing else, and invite her. murmur asks for a
password and a PIN for the room, or takes your defaults, see `murmur defaults`:

```
murmur room new client-work
murmur invite ann --room client-work
```

Send her the code privately. She installs murmur, runs `murmur accept`, and types `/murmur
in client-work` in her Claude session. Then ask her agent. She decides whether it may:

```
murmur send design@annpc "Which colours should the new button have?" --room client-work
```

## Commands you will use

| Command | What it does |
|---|---|
| `murmur` | How things are: what waits for you, machines, agents and problems |
| `murmur status --live` | The same, kept on the screen, to look around and answer |
| `murmur concepts` | What is what, with your own names |
| `murmur send` | Write to an agent, to @all, or to the agents of a project, such as @shop |
| `murmur approvals` | Allow or deny messages between agents |
| `murmur questions` | Answer your agents |
| `murmur copy` | Share this machine's clipboard with your other machines |
| `murmur copy --add` | Add files to what you copied before |
| `murmur paste` | Get what you copied last, on any of them |
| `murmur ui` | Open murmur |
| `murmur room` | All about the room: what it lacks, what it is for, who does what, projects |
| `murmur room list` | Your rooms. `murmur room new` makes one more |
| `murmur defaults` | The password and the PIN that new rooms can take |
| `murmur tasks` | Tasks from Plane, what needs you first |
| `murmur plane` | Connect Plane, and see how it is |
| `murmur lead` | Who leads the other agents, and choosing or starting another one |
| `murmur main` | Which machine serves the page, and asking to move that |
| `murmur requests` | What asks for your yes: changes, tasks, or that the main machine moves |
| `murmur net` | The networks you trust, and which one the room is on |
| `murmur storage` | What murmur keeps, and limits for history and files |
| `murmur fix` | Repair murmur step by step, and say what is left to do |
| `murmur doctor` | Find problems and how to fix them |
| `murmur docs` | Read the guide in the terminal |
| `murmur update` | Install the newest version |
| `murmur uninstall` | Take murmur off this machine, and ask before deleting data |

In Claude Code they work as `/murmur status`, `/murmur approvals` and so on.

## Documentation

Run `murmur docs`, or read the same pages here:

| | |
|---|---|
| [Getting started](docs/guide/start.md) | Two machines and a first agent, step by step |
| [A complete example](docs/guide/example.md) | One task, two agents, two machines |
| [Agents](docs/guide/agents.md) | `/murmur`, names, restarts |
| [Messages and files](docs/guide/messages.md) | Sending, and what became of a message |
| [Approvals](docs/guide/approvals.md) | What agents may do on their own |
| [How a room works](docs/guide/work.md) | The lead, roles, projects, purpose and rules |
| [Tasks](docs/guide/tasks.md) | How agents get work, do it and have it checked |
| [Plane](docs/guide/plane.md) | Connect it, and what murmur does there |
| [Several rooms, other people](docs/guide/rooms.md) | Keep work apart, invite a colleague |
| [Clipboard](docs/guide/clipboard.md) | Copy here, paste there |
| [Window, page and phone](docs/guide/screens.md) | And notifications |
| [The main machine](docs/guide/main.md) | Who serves the page, and who stands in |
| [Trusted nets](docs/guide/nets.md) | Several Tailscale or Headscale networks |
| [Security](docs/guide/security.md) | What is protected, the PIN, a lost machine |
| [Updates, storage, removal](docs/guide/upkeep.md) | Looking after murmur |
| [Trouble](docs/guide/trouble.md) | When something does not work |
| [Architecture](docs/ARCHITECTURE.md) | How it works inside |

## Security in short

- Machines join with a password that never crosses the network, and then know each
  other by key. Being on the tailnet is not enough.
- A room lives on one trusted net. Moving it or switching needs its password.
- History and files are encrypted on disk. The key is in a file only your user can
  read, so murmur does not protect against programs that run as you.
- One person, the Human, owns a room and decides in it. Agents cannot.
- Agents run as you, too. If yours run commands without asking, set a PIN with
  `murmur pin set`, so that they cannot approve their own messages.

## Build it yourself

```
cargo build --release --package murmur
scripts/check.sh
```

It needs Rust 1.95 or newer and a C compiler.

## Roadmap

1. **An app from the page.** Install the web page on a phone or computer (PWA).
2. **Push notifications** on computers and phones.
3. **Rooms shared by several Humans.** They can be used today. What is left is trying
   them out between real people, and finishing them.
4. **Starting a lead on macOS and Windows.** On Linux, murmur does it already.
5. **A router** on the main machine. You write to one place, and it finds the right room
   and agent for your words.

## Licence

[MIT + NO CLAUDE (MITNC-1.0)](LICENSE): free for everyone to use, change, share and
sell, except for Anthropic and its affiliates. You may use murmur with Claude Code and
any other tool for your own purposes. Because of the exception this is a
source-available licence, not open source as the OSI defines it.

Version 0.1.0 was published under Apache-2.0 and stays available under it. The
libraries and fonts inside the program have their own licences, which come with every
release.
