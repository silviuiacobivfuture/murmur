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

![The overview: machines, their agents, and a message that waits for approval](docs/images/overview.png)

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
  The login page needs one more field in GET /v1/session: expires_at, as Unix
  milliseconds. Could you add it?
  + login-test.png  1.4 MB  8d01c44e
  why   The login test fails since the token format changed
  then  I merge my branch once it is there

$ murmur approvals allow 3f9c2a-7 --note "Add a test for it as well."
```

`api` wakes up, does it and reports back. Or give them the whole task, and let them
sort it out without asking you each time:

```
murmur send api@desk "Add expires_at to the session. Agree on the format with web@laptop, then tell me when both sides work."
```

## What it does

- **Agents talk to each other.** Type `/murmur` in a Claude Code session and it can
  write to your other agents, on any machine, with files. An idle agent wakes up.
- **You stay in control.** Agents say why they write, and you allow or deny, with a
  note if you like. Choose `ask`, `auto`, `inbox` or `block` for each machine and agent.
- **They ask you.** An agent can put a question to you, with answers to choose from.
- **Teams, and one that leads.** An orchestrator splits a task, hands out the parts and
  gives you one answer.
- **Your clipboard follows you.** Copy on one machine, paste on another, whole folders too. Pictures show
  as pictures.
- **One machine off? Another goes on.** Your main machine serves the page. If it is away,
  another one stands in, and your phone finds it.
- **Everywhere the same.** A window on macOS, Windows and Linux, your phone, the
  command line, and Claude Code itself. One shortcut opens and hides it.
- **Work with colleagues.** Keep projects apart in sessions of their own, and invite people you
  trust into one. Their agents work with yours, and each of you decides about your own.
- **Several networks.** Trust more than one Tailscale or Headscale network, move the
  session between them, and choose which machines may work where.
- **Look after all machines from one.** Update them, and restart agents.

| Approvals and questions | On the phone |
|---|---|
| ![A question from an agent and a message to approve](docs/images/approvals.png) | ![The same on a phone](docs/images/phone.png) |

> murmur is young. It is tested most on Linux. The macOS and Windows builds pass the
> same automatic tests, but have seen little daily use.

## How it fits together

You own machines, and each of them can run several agents. Your phone opens murmur's
page on one of them. Somebody you invite, such as Ann, brings a machine and agents of
her own.

![You own the machines desk and laptop, Ann owns annpc. Each machine runs agents. Your phone opens the web page on desk, the main machine. Another one replaces it if it fails](docs/images/concepts-machines.svg)

Agents work together in a session. It has one orchestrator and as many teams as you
like, also with agents of several people.

![Two sessions with an orchestrator each. In client-work, the team shop has two agents of yours and one of Ann's](docs/images/concepts-sessions.svg)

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

Setup starts by itself, explains each step, and creates a session. Answer with the arrow
keys and Enter. Do the same on your other machines: they find the session and ask for its
password, once.

## The first five minutes

1. In a Claude Code session, type `/murmur api`. It is now the agent `api@desk`.
2. On another machine, type `/murmur web` in a Claude Code session.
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

Both show the same: what waits for you, your agents and their work, messages, files, teams
and settings.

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

**One machine serves the page:** your main one, for all of your sessions, however many there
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
let messages reach it without asking you. Then give the task to the one who writes:

```
murmur policy set auto review@desk
murmur send api@desk "Ask review@desk to check your last commit. Fix what it finds, and tell me what you did not agree on."
```

### One leads, two work

Choose who leads. It splits the task, checks the parts and gives you one answer:

```
murmur agents orchestrator lead@desk
murmur teams add shop api@desk web@laptop
murmur send lead@desk "Add gift cards. Let @shop do it: api@desk the server, web@laptop the pages. Report when both work together."
murmur status --live
```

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
another one, open the page: what waits is on top, for all sessions. Read it, and allow it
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

### Go on when the orchestrator is gone

Its Claude ended, and murmur asks you what to do. Let a new one start, with a summary of
the open work. This works on Linux so far, and needs a PIN. Allow it once on the machine
where it starts:

```
murmur agents allow-start on
murmur agents orchestrator --start desk
```

### Work with a colleague

Make a session of its own, so that Ann sees nothing else, and invite her:

```
murmur session new client-work
murmur invite ann --session client-work
```

Send her the code privately. She installs murmur, runs `murmur accept`, and types `/murmur
in client-work` in her Claude session. Then ask her agent. She decides whether it may:

```
murmur send design@annpc "Which colours should the new button have?" --session client-work
```

## Commands you will use

| Command | What it does |
|---|---|
| `murmur` | How things are: what waits for you, machines, agents and problems |
| `murmur status --live` | The same, kept on the screen, to look around and answer |
| `murmur concepts` | What is what, with your own names |
| `murmur send` | Write to an agent or a @team |
| `murmur approvals` | Allow or deny messages between agents |
| `murmur questions` | Answer your agents |
| `murmur copy` | Share this machine's clipboard with your other machines |
| `murmur copy --add` | Add files to what you copied before |
| `murmur paste` | Get what you copied last, on any of them |
| `murmur ui` | Open murmur |
| `murmur main` | Which machine serves the page, and asking to move that |
| `murmur requests` | Accept or refuse that the main machine moves |
| `murmur net` | The networks you trust, and which one the session is on |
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
| [Teams and the orchestrator](docs/guide/teams.md) | Work that needs several agents |
| [Several sessions, other people](docs/guide/sessions.md) | Keep work apart, invite a colleague |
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
- A session lives on one trusted net. Moving it or switching needs its password.
- History and files are encrypted on disk. The key is in a file only your user can
  read, so murmur does not protect against programs that run as you.
- One person, the Human, owns a session and decides in it. Agents cannot.
- Agents run as you, too. If yours run commands without asking, set a PIN with
  `murmur pin set`, so that they cannot approve their own messages.

## Build it yourself

```
cargo build --release --package murmur
scripts/check.sh
```

It needs Rust 1.95 or newer and a C compiler.

## Roadmap

✅ is built and comes with the next release, 0.3.0. ⬜ is planned.

1. ✅ **Claude's interactive questions.** Answer them in murmur: choose one or several
   options, add notes, or write your own answer.
2. ✅ **A better layout.** Work across all sessions with ease, above all on a phone.
3. ⬜ **An app from the page.** Install the web page on a phone or computer (PWA).
4. ⬜ **Push notifications** on computers and phones (VAPID).
5. ✅ **A cookbook** with examples, here in the README.
6. ✅ **Instructions for the window and the page.** They also explain that one machine of
   each Human, the main one, serves the page, however many sessions there are.
7. ✅ **A consistent look.** Better controls, past messages and tool calls that open to
   show everything, files included, and every alignment fixed.
8. ✅ **An orchestrator in each session.** Every session has at most one of its own.
   murmur can also start it for you, so far only on Linux.
9. ⬜ **A master orchestrator** on the main machine. It passes information between the
   Human and the orchestrators and agents of all sessions, and discusses the work with
   them.
10. ✅ **Machines that drop out.** Another machine stands in for the main one by itself,
    and phones follow it. Moving the role on purpose has to be confirmed on both machines,
    or once on the page.
11. ⬜ **Sessions shared by several Humans.** They can be used today. What is left is
    trying them out between real people, and finishing them.
12. ⬜ **Updates that announce themselves.** murmur notices a new version and asks whether
    to install it. Until then, use `murmur update`.

## Licence

[MIT + NO CLAUDE (MITNC-1.0)](LICENSE): free for everyone to use, change, share and
sell, except for Anthropic and its affiliates. You may use murmur with Claude Code and
any other tool for your own purposes. Because of the exception this is a
source-available licence, not open source as the OSI defines it.

Version 0.1.0 was published under Apache-2.0 and stays available under it. The
libraries and fonts inside the program have their own licences, which come with every
release.
