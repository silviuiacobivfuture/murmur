# murmur architecture

Peer-to-peer messaging, file transfer and shared clipboard history for Claude
agents and the people running them, over any Tailscale or Headscale tailnet.

## Model

    session 1--* machine 1--* agent

- **Session**: a trust domain. Identified by a random ID; the name is a label.
- **Human**: the one person who owns a session with all its machines, and decides
  everything in it. There is no account: whoever can use one of the machines as its
  owner is the Human, and a PIN protects the important actions. Agents see
  `sender="human"`. Machines before 0.1.4 say `user` for the same.
- **Machine**: an enrolled device. Identified by its Ed25519 public key, never
  by hostname or IP address.
- **Agent**: one opted-in Claude instance on one machine. Keyed by the Claude
  `session_id`, so a resumed instance keeps its identity and inbox.
- **Team**: a named group of agents from any machines. An agent can be in many.
  `@team` addresses all of its members, each under its own receive policy.
- **Agent**: one Claude Code instance that was added with `/murmur`. Address:
  `agent@machine`.
- **Names**: an agent is named after its Claude session and follows its renames.
  A machine's hostname is only the suggested name, and it can be renamed from any
  machine. Messages and teams refer to machine IDs, so renaming breaks nothing.

Machines and agents are separate types with separate status. An agent is never
reported online when its machine is unreachable.

## Processes

One binary, `murmur`:

- `murmur daemon`: owns all state, network connections and policy decisions.
- `murmur desktop`: shows notifications and the cursor badge. It is separate
  because a background service may have no display. It runs once per desktop
  session, started by i3 or by the daemon.
- Everything else (CLI, `murmur mcp`, hooks, UI) is a thin client of the daemon
  over a local socket (Unix socket, or named pipe on Windows). Only the current
  OS user can open the Unix socket. Programs there also refuse a socket or
  folder that belongs to another user, except root, since they send it passwords
  and PINs. On Windows another local user can open the pipe for reading, but
  cannot send requests; who created it is not checked.

No client reads the store or opens a peer connection itself.

## Security

- The tailnet provides reachability, not trust. Every peer must authenticate.
- Joining uses a PAKE. The password never crosses the network, and captured
  traffic does not allow offline guessing. Failed attempts are rate limited.
- After joining, machines authenticate by key over mutually authenticated QUIC.
- Membership changes are signed by an enrolled machine. Removal always wins over
  concurrent older state. Two machines that remove each other are both removed,
  because otherwise a stolen one could win. A removed machine keeps what it already received, and
  still knows the password, so change the password after removing a machine
  that may be in someone else's hands.
- History and blobs are encrypted at rest. Keys live in an owner-only file
  in the data folder. They are not in the OS keyring, so startup never waits
  for one to be unlocked.
- Before joining, a machine reveals its session name and ID only to nodes owned
  by the same tailnet user. Other machines, such as tagged ones, join with
  `murmur join --through <address>`, and learn the name only after proving the
  password.
- An optional PIN protects actions only the Human may take: approving, changing
  policies, writing as the Human, removing machines, changing the password and
  pairing phones. It applies on every machine and unlocks one connection at a
  time; a new PIN locks them all again. `murmur pin reset` replaces a forgotten
  one, with the session password. It stops agents that use murmur's commands from
  acting as the Human, but a program can still pose as an agent of its own machine,
  because hooks cannot know the PIN. Nor can it stop a program running as the same
  user from reading murmur's files or controlling the screen.
- Prompts stay private. Other machines see that an agent works, what it reports
  itself with the `activity` tool, and its answers to messages the Human sent
  through murmur. They never see what the Human types in a Claude session.
- Text from another agent is untrusted input and is always labelled with its
  origin when shown to an agent.

## Receive policy

Resolved per agent, then per machine, then the built-in default.

| Policy | Effect |
|---|---|
| `ask` (default) | Notify the Human; deliver after approval |
| `auto` | Deliver and wake the agent immediately |
| `inbox` | Deliver on the agent's next turn; never wake |
| `block` | Reject and tell the sender |

Policy controls delivery only. It never changes the receiving Claude instance's
own permission mode. The receiving machine is the authority for an approval, and
the first answer wins. Every control works from every machine in the session:
policies, approvals, teams, renaming and removal. Changes to another machine
travel through the signed log, and wait if it is offline. Hop and rate limits apply under every policy.

Messages written by the Human, on any machine in the session, skip `ask`: the
person who would approve them wrote them. `inbox` and `block` still apply.

What the agent says at the end of a turn that such a message started is recorded
as an answer and shown to the Human on every machine. This goes on through later
turns, and through replies to questions the agent asked other agents about it,
until the Human types in the Claude session or another agent starts something new.

## Steering

The Human decides with the reason in view, from any machine and interface.

- **Reasons.** `Event::Reason` is written just before the message it explains: why
  it is sent and what follows. Agents must give one. Older versions keep and pass
  on the event without showing it.
- **Decisions with a note.** The note goes to the sender as a message from the
  user, so it needs the PIN if one is set.
- **Questions.** `ask_human` records `Event::Question`, with up to 8 options. A
  message from the Human that replies to it answers it. An agent can have 20
  questions open.
- **Tasks.** The Human's message may let agents work together (the default when a
  person writes it, `--ask-each` or the switch next to Send to turn it off).
  Messages an agent sends while it works on that message carry the task, and are
  delivered without asking. The receiver checks that the task is really a message
  of the Human that allows it and that the sending machine was given it. Block and
  Inbox still apply, and so does the limit on long exchanges. The Human's next
  message begins a new task.
- **Orchestrator.** One agent leads the work: the first that joins, until the Human
  chooses another. The latest choice wins everywhere. It gives no extra rights.

## Looking after the other machines

- **Facts.** Machines that speak protocol 2 tell each other their version, running
  subagents, which agents can be restarted, and how an update went. The message is
  JSON, so later versions can add to it. Older machines are never sent it, and are
  shown as 0.1.1 or older.
- **Orders.** `Event::Order` asks a machine to update or to restart an agent. It is
  carried out once, when it arrives. A machine that was away updates when it is
  back; a restart older than 10 minutes is dropped. Both need the PIN if one is set.
- **Updates.** The daemon starts `murmur update` outside its own service, because
  the update restarts it. Only the newest signed release can be installed this way.
- **Restarts.** Nothing can restart a program in someone's terminal from outside.
  `murmur claude` therefore runs Claude Code itself, waits for the daemon, and
  starts it again with the same options and `--resume`.

## Reconciliation

- Each machine writes its own append-only log with a gapless sequence number.
- On connect, peers exchange version vectors and send only missing entries.
- An entry comes from its author if the receiver is connected to it, and otherwise
  from one of the machines that have it. The others wait 3 seconds, and send it
  only if nothing arrives. Machines tell each other which ones they are connected
  to, and once a second at most what is new in their store.
- Delivery is at least once on the wire and once to the agent, by deduplicating
  on message ID. Readers confirm what they read. A message is handed out again if its
  reader ended before that, so one that dies in the middle can leave a message
  to be read twice.
- Ordering for display uses a hybrid logical clock, so clock skew cannot reorder
  a conversation.
- Messages for offline machines stay queued on the sender until acknowledged or
  expired.
- An agent is offline when its Claude instance ends or its machine cannot be
  reached. Its messages wait for it.
- Wake from sleep triggers an immediate reconnect. Otherwise a missing machine is
  tried again after 1 to 60 seconds.
- Peer addresses are stored and shared between members, so machines still find
  each other while the coordination server is down.

## Startup and persistence

- The password is entered once per machine, when creating or joining a session.
  It is not stored. The machine key is, so restarts, reboots and upgrades never
  prompt for it.
- Autostart is on by default and set with `murmur service enable|disable`:
  systemd user unit on Linux, LaunchAgent on macOS, per-user logon task on
  Windows. None of them needs the UI to be open.
- The daemon restarts after a crash with backoff. Queued messages, pending
  approvals and partial transfers are durable and resume.
- If the tailnet is down at startup, the daemon stays up, serves local history
  and connects when the tailnet returns.

## Tailscale and the first network

`murmur setup`, and `murmur doctor --fix`, bring a machine into a network. The install
scripts only start setup, so all of this is in `commands/network`.

- **Installing.** Setup shows each command, then asks. It never does this with `--yes`,
  `--json` or without a terminal. Commands get their arguments directly, not through a
  shell. The download goes to a new private folder.

  | System | Way |
  |---|---|
  | Arch | its package, with pacman |
  | NixOS | not by murmur; the setting is shown |
  | Other Linux | Tailscale's `install.sh`, then `tailscaled` is started if needed |
  | macOS | Homebrew's `tailscale-app`, or Tailscale's package if its signature is right |
  | Windows | winget, or Tailscale's MSI |

- **Address.** It must be https, without a user name, password or path. Plain http needs a
  person who confirms it after a warning. Setup asks the server for its public key first
  (`/key`), which every such server answers, and waits at most 8 seconds.
- **Login.** `tailscale login` adds a network and leaves the current one first. If it
  fails, ends after 10 minutes or is stopped, setup switches back.
- **Rights on Linux.** The login always runs through sudo. Tailscale's operator is a
  setting of each network, so even an operator loses it in the middle of a new login.
  Setup asks whether you should be the operator of the new network. Without it, the
  daemon can neither list nor switch networks; reading the status, the control server
  and the network's name works for every account.

## Errors and guidance

Every error has the same form in the CLI, MCP, UI and `--json`:

    error[tailnet.shields_up]: other machines cannot reach this one
      why: Tailscale is blocking all incoming connections
      fix: tailscale set --shields-up=false

- Codes are stable and documented. `murmur explain <code>` gives the full text.
- `murmur doctor` checks every layer (tailnet, firewall, daemon, keys, peers,
  hooks, hotkeys) and prints one fix per problem. It changes nothing unless
  run with `--fix`, which asks before each change.
- Empty states say what to do next, for example how to enable a first agent.
- Setup can be interrupted and rerun safely. It starts again from nothing.

## Updates

- `murmur update` installs the latest release; `--check` only reports it, and
  `--version` selects one.
- Releases are signed. The public key is compiled into the binary, and an
  unsigned or badly signed download is never executed.
- The binary is replaced atomically and the previous one is kept. If the
  restarted daemon fails its health check, the previous version is restored.
- Stored data has a format number. A version that does not know it changes nothing
  and says so. A version that raises it must convert older data.
- Peers use the newest protocol both know, so machines can be updated one at a
  time. If they share none, the error names the machine that must be updated.

## Transfers

Files are content-addressed, sent in chunks on their own streams, verified on
receipt and resumable. Messages have priority over bulk data.

## Storage limits

Every machine cleans up by itself, at start and every hour, oldest first.

- It keeps the newest 1,000 messages for each recipient and 1,000 clips, and at
  most 1 GiB of history. `murmur storage keep` changes the counts. Open messages
  and everything from the last 8 days stay, so machines that were away miss nothing.
- A deleted entry keeps its signed header of about 200 bytes, because the logs must
  stay gapless. Entries that shape the session, such as names and teams, stay whole.
- Received files use at most 10 GiB. A deleted one is fetched again on request, if
  another machine still has it. Partial downloads end after 7 days without progress.
- When the disk runs low, files go first and then history. When it is almost full,
  new clips and files are refused so that messages still fit.
- Messages that nobody took expire after 7 days, and the sender is told.

## Web page

The same views and actions as the window, embedded in the binary. It is murmur's
window on macOS, on Windows and on Linux without i3, where `murmur ui` turns it on
and opens it in the browser. Phones use the same page.

- It looks like the window: same font, icons, wording and layout. `crates/murmur-web`
  has one file for each view, as `crates/murmur-window` does. A change to one belongs
  in the other as well.
- Answers are compressed. A browser keeps the page's own files and asks each time
  whether they are still the same; what belongs to the session is never kept. After
  a change the page loads the 20 newest entries, and more only if there is a gap.
- Off until `murmur web enable` or `murmur ui`. It listens only on the tailnet
  address. A click on a notification never turns it on.
- Being on the tailnet grants nothing. Each device is paired once with a single-use
  code that expires, and can be revoked. `murmur ui` pairs this machine's browser
  under the name `<machine>-browser`, and still asks there first. The code reaches
  the browser in a private file, since other accounts can read program arguments.
- Traffic is encrypted by the tailnet. Cookies are HttpOnly and SameSite=Strict;
  the Host and Origin headers are checked, and no third-party content is loaded.
- To find out why a phone cannot connect, the daemon remembers in memory when each
  other address last reached the page. `murmur web` combines that with what
  Tailscale says about the user's phones: none seen, offline, or online but never
  here. The window and the page show the last visit and point to that command.
- Not offered: creating, joining or leaving a session, its password, and resetting
  the PIN. They decide who belongs to the session.
- If a PIN is set, the page asks for it before it removes machines, pairs or removes
  devices, turns itself off or changes storage limits. Everything else is what a
  paired device is for.

## Files and pictures

- Each machine has its own limits for files from others: the space (10 GB) and the
  largest that comes by itself (1 GB). Beyond the space the oldest go first.
- Previews are made by the daemon: PNG, JPEG, GIF and WebP up to 32 MiB, one at a time
  and with bounded memory, at most 960 pixels wide or high. Windows and pages only get
  this copy, never the bytes another machine sent.

## Sending

quinn's standard congestion control (Cubic) slows down for every lost packet. With
`fast-sending` a machine uses BBR instead, which goes by the measured speed. quinn calls
its BBR experimental, so it is off by default. It belongs to the sending side, and
changing it opens the connections again. In a test with 1.5 % of the packets lost, 8 MB
took 0.8 instead of 24.5 seconds.

## Trusted nets

A *net* is one Tailscale or Headscale network that the Human has registered.

- **Identity.** A net is the address of its control server plus the tailnet's name, both
  as the local Tailscale client reports them. Its label is only for people.
- **One list for the session.** Every machine knows the trusted nets and which machines
  may work on each. The list travels in the session's signed log and is encrypted on
  disk like all of it. murmur finds the networks this machine's Tailscale client is
  logged in to and suggests them, but trusts none by itself: adding one needs the
  password.
- **One net is active at a time** on a machine, since the client has one active profile.
  Logins and keys stay with Tailscale; murmur only remembers which profile is which net.
- **A session belongs to one net,** chosen when it is created. The Human can move the
  whole session to another trusted net. The other machines then say that it moved and
  how to follow; murmur never switches a machine's network without being told there. One
  that was off during the move is told with `murmur net move` and the password, or hears
  of it when it switches to the new net: a machine on any trusted net may dial, but only
  one on the session's net answers.
  Sessions from before this have no net and work as before until one is chosen.
- **A machine works only on nets it is registered for.** Joining registers it for the
  session's net. A machine that was taken off a net stays off when the session moves there.
  Machines keep no connection to one that is not registered.
- **On another net** the daemon does not answer machines of the session. It says
  which net the session needs, which one is active, and how to switch.
- **Password.** Registering, changing, removing and switching nets, and other settings of
  this kind, ask for the session password every time, in the window, the page and the
  terminal. There is no unlocking for a while, unlike with the PIN. The daemon checks it
  against the OPAQUE verifier, with the same limits on wrong attempts as for joining.
  Inside Claude Code nobody can type it: what is typed there stays in the conversation.
  `/murmur net use` therefore says to do it in murmur's window, page or a terminal.
- **At rest** the list is encrypted and authenticated like history. The password itself is never
  stored, logged, shown, or taken from an argument or the environment. A program that runs as the same system user can still read that key,
  and can use Tailscale directly; murmur cannot prevent this, and the guide says so.
- **Switching** cuts everything that uses the tailnet, such as remote desktops, SSH and
  the page on the phone. murmur says so first.

## Cursor badge

On X11 with i3, a small badge appears beside the pointer when a clip, file or
agent message is sent, arrives, fails or needs approval.

- It shows direction, the other machine and, for files, progress. It follows
  the pointer and disappears about a second after the activity ends.
- It never takes focus and clicks pass through it.
- Simultaneous events are combined into one badge.
- It never shows message text or clipboard contents, since the screen may be
  shared.
- `murmur config set cursor off|files|clips|all` controls it. The default is
  `all`. It is hidden while a window is fullscreen or notifications are paused.
- It uses no CPU when idle: no window exists and the pointer is not polled.

## Notifications

Every event goes to the best channel that works, in this order: cursor badge,
system notification, status bar item, then the next CLI command's output. A
channel that fails is skipped and reported by `murmur doctor`. Approval requests
always also use a system notification, and stay listed until answered. On Linux
that notification closes after 15 seconds.

Each machine has its own setting, under Settings or with
`murmur config set notifications`:

- `simple`, the default: no buttons. A click opens murmur, where the reason stands.
- `buttons`: Allow and Deny in the notification. dunst shows them in a menu that
  takes the keyboard.
- `off`: none. Requests wait in murmur, the status bar and the next command's output.

## Window

- Views: overview (machines and their agents), conversations, clipboard history,
  transfers, approvals and settings.
- The Human can write directly to any agent in the session. The sender is recorded as
  the Human on that machine, never as an agent.
- Every action shows its result: queued, received, awaiting approval, delivered,
  rejected or expired. Nothing fails silently.
- Everything works from the keyboard, and state is never shown by colour alone.

## Platforms

| | Linux + i3 | Linux other | macOS | Windows |
|---|---|---|---|---|
| Daemon, CLI, MCP | yes | yes | yes | yes |
| Notifications, clipboard | yes | yes | yes | yes |
| Hotkeys | set up by murmur | bind them yourself | bind them yourself | bind them yourself |
| Window | yes | in the browser | in the browser | in the browser |
| Cursor badge | yes | no | no | no |

Default hotkeys: `Ctrl+Alt+Shift` with `C` (share the clipboard), `V` (paste the
newest shared clip) and `M` (window, with the full history). Setup suggests the
first set that nothing else uses, Moonlight included, and accepts others. Elsewhere, bind keys to `murmur copy` and `murmur paste` in the
system's own settings.

## Engineering rules

1. No source file exceeds 400 lines. `scripts/check.sh` enforces this.
2. Dependencies point inwards: clients -> protocol <- daemon. Domain types do no
   I/O.
3. Each crate has one public error enum. Errors carry a stable code, a message
   saying what failed, and a hint saying what to do. No `unwrap` outside tests.
4. Every feature is one daemon request type. CLI, MCP and UI expose that same
   request, with the same names and fields.
5. Every CLI view supports `--json`. Prompts appear only on a terminal, and each
   prompt has an equivalent flag.
6. All queues and buffers are bounded.
7. Performance claims need a benchmark in the repository.
