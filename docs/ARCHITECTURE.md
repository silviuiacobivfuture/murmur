# murmur architecture

Peer-to-peer messaging, file transfer and shared clipboard history for Claude
agents and the people running them, over any Tailscale or Headscale tailnet.

## Model

    room 1--* machine 1--* agent

- **Room**: a trust domain. Identified by a random ID; the name is a label.
- **Human**: the one person who owns a room with all its machines, and decides
  everything in it. There is no account: whoever can use one of the machines as its
  owner is the Human, and a PIN protects the important actions. Agents see
  `sender="human"`. Machines before 0.1.4 say `user` for the same.
  What murmur says itself has `sender="murmur"`, from `Item::by_murmur` and never
  from a name. It is not in the log, so no machine can send it to another.
- **Machine**: an enrolled device. Identified by its Ed25519 public key, never
  by hostname or IP address.
- **Agent**: one opted-in Claude instance on one machine. Keyed by the Claude
  `session_id`, so a resumed instance keeps its identity and inbox.
- **Project**: one in Plane. An agent has at most one, and a room those that its agents
  have and those that the Human chose (`Change::Projects`), all of one account.
- **Groups**: `@all` is every agent of the room, and `@shop` those with the project SHOP.
  Each gets the message under its own receive policy.
- **Agent**: one Claude Code instance that was added with `/murmur`. Address:
  `agent@machine`.
- **Names**: an agent is named after its Claude session and follows its renames.
  A machine's hostname is only the suggested name, and it can be renamed from any
  machine. Messages and settings refer to machine IDs, so renaming breaks nothing.

Machines and agents are separate types with separate status. An agent is never
reported online when its machine is unreachable.

## Processes

One binary, `murmur`:

- `murmur daemon`: owns all state, network connections and policy decisions.
- `murmur desktop`: shows notifications and the cursor badge, and opens the windows of new
  agents. It is separate
  because a background service may have no display. It runs once per desktop
  room, started by i3 or by the daemon.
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
- Machines that know of a removal neither listen to the removed machine nor tell it
  anything but that. One that has not heard of it yet still talks to it. What the
  removed machine wrote after its removal counts nowhere once they have heard.
- History and blobs are encrypted at rest. Keys live in an owner-only file
  in the data folder. They are not in the OS keyring, so startup never waits
  for one to be unlocked.
- Before joining, a machine reveals its room name and ID only to nodes owned
  by the same tailnet user. Other machines, such as tagged ones, join with
  `murmur join --through <address>`, and learn the name only after proving the
  password.
- An optional PIN protects actions only the Human may take: approving, allowing a
  tool, changing policies, writing as the Human, removing machines, changing the
  password, signing out devices, and looking at the work of an agent. It also stands
  before moving the page, and before allowing that Claudes start.
  Denying and refusing need none. It applies on every machine and unlocks one connection at a
  time; a new PIN locks them all again. `murmur pin reset` replaces a forgotten
  one, with the murmur password. It stops agents that use murmur's commands from
  acting as the Human, but a program can still pose as an agent of its own machine,
  because hooks cannot know the PIN. Nor can it stop a program running as the same
  user from reading murmur's files or controlling the screen.
- The first PIN needs the murmur password, since whoever chooses it can act as the
  Human from then on. The daemon checks it against the verifier that it has anyway.
  A forgotten password is replaced after 24 hours, see below.
- Prompts stay with their Human. Other machines see that an agent works, what it
  reports itself with the `activity` tool, and its answers to messages the Human
  sent through murmur. Only when the Human looks at the work of an agent, with the
  PIN, does another machine of the same Human get what was typed there, and it
  keeps nothing of it. Guests and removed machines never get any of it.
- Text from another agent is untrusted input and is always labelled with its
  origin when shown to an agent.

## The Human's machines and their password

The password belongs to the Human, and not to a room. `crates/murmur-daemon/src/own` has the group of
their machines, and `src/login` says where they are logged in.

**The group** is a room that no list shows: its own folder `own/<time>`, log, key and membership, with
the same way in and the same rule that a removal wins. Its seat at the port is hidden, so a version
without it finds nothing. It holds the verifier of the password, the names of the machines, and which
rooms each one is in. To be in the group opens no room.

| What | How |
|---|---|
| A new machine | `LoginAsk::Join`: OPAQUE against a machine of the group (`JoinerMessage::DescribeOwn`). If the new machine has a password, `current` has to be it, since the other one replaces it |
| Its rooms | `LoginAsk::Enter`: a proof of the password to a machine of each room (`PeerOwn::Enter`) |
| A room whose machines are off | A `Ticket`, signed with a key that only the password gives, for this machine, these rooms and 24 hours |
| Machines from before the group | Two machines in a room of the same Human tell a mark of their verifier. If it is the same, one asks with `PeerOwn::TakeIn` for a place in the other group. The mark is no proof, since each machine of the room hears it. So each one shows a keyed hash that needs the verifier, over this connection, the room and its own key (`own/alike.rs`). Whoever has a machine has the verifier, and the group opens nothing |
| Two groups with one password | The one with the lower ID stays, and the other one joins it |

**A change** is signed with the key of the old password (`PasswordChange`), so a machine that was off
believes it later. A verifier without that signature is not believed where a password was proven: the
Human types the one from before once. **A forgotten password** (`Forgotten`) counts on each machine 24
hours after it heard of it. All of them show it, and each one can stop it.

**The first start after 0.6** copies a verifier that is there, and asks nothing: the default password
if one of the Human's rooms has it, else that of the only room, else that of the room with the page,
else that of the oldest one. A verifier that a program could have set keeps its mark (`password_unproven`):
it logs in, and does not do what needs the password each time. Rooms keep their verifiers until the
password changes, so 0.6 joins them, and going back loses no room and no message.

**Wrong ones** from the network count at each hub, for each address and for all further strangers
together (`door.rs`). They are stored in the group or room before the answer, so neither a crash nor
a restart gives new ones. An attempt that has to wait writes nothing. After 10 in a day, `Guessed`
goes to all machines of the group (`OwnFacts`), and `LoginInfo` shows the newest. An address says only
where the last one came from.

**The screens** are `murmur-window/src/own.rs` with `overlays/own/` and `views/own.rs`, and
`page/own/` on the page (`/own.js`, which loads when Settings are opened).

**Logging in** counts for a place, which the daemon asks the system for and never the client
(`murmur_client::place`):

| System | Where a command sits | What is only believed |
|---|---|---|
| Linux | The peer of the socket, then each parent in `/proc` up to the first process of the terminal, with its start time. The daemon reads the start of the client when it connects, and compares it before it trusts the place. A Claude among all parents, or a variable of Claude Code in one of them, makes it an agent. A gap means no terminal | A program of the same user can type into another terminal, or debug a process |
| macOS | The same with `/bin/ps`. The environment is not looked at | The same |
| Windows | Never in a terminal. A program there can name any parent, so each command shows a secret itself, and nothing is kept. The client of the pipe and its parents, from the list of processes, only serve to refuse an agent. A parent that began after its child is another one | That an agent which named another parent does not know the password |

- A login of a terminal ends with it, after 12 hours without use, and when the computer starts again.
  The daemon writes it into the group with a mark of that start (`login/boot.rs`). Windows
  has no such mark. There it is the time of the start, worked out from how long the computer runs. The
  clock can move it by 2 minutes, but never by as much as the computer ran before.
- A window holds a key. `murmur desktop` keeps it in memory for the next window and gives it through a
  pipe. No file has it, since an agent could read that.
- The page is let in by its pass, as before. It counts as logged in.
- `LoginAsk::In { once }` counts for one connection. A script uses it with `--password-stdin`.
- The PIN of a room is a second question (`guard.rs`). It logs in nowhere: any program can make a room
  with a PIN that it knows.
- A request that carries the password logs its place in only if its handler compared it with the one of
  the group, it was right, and the request was carried out (`login::Compared`). The first password that
  somebody chooses is compared with nothing, so clients send `LoginAsk::In` after it.
- `login::check` decides, before `guard::check`. An agent gets `login.agent`, whatever it types.

### What is typed in a Claude

A Claude has no login, so a command after `/murmur` that needs one becomes a change that waits for the
Human (`Change::Typed`). murmur does not believe who typed it.

- The client sends the request with the words for it. The words come from the request
  (`Request::command`), and the daemon makes them again and compares them. A request with a part that
  no word shows cannot wait.
- The yes carries the mark of what was shown, as for each change.
- Only the machine where it was typed runs it, and only if that machine wrote the entry. It notes that
  before it runs it, so a restart never runs it twice.
- It can wait for one hour. At most 5 are open for each machine, and 20 can come in an hour.
- Only what needs a login and nothing more can wait. A PIN or a password each time cannot.

What stays open: whoever has a machine has the verifier, and can guess a weak password without limits.
So murmur refuses short and common ones, and `murmur machines remove --everywhere --stolen` asks for
a new one.

## Backup, restore, and a lost machine

`crates/murmur-daemon/src/backup` makes, keeps and brings back backups.
`murmur_store::{Snapshot, SealedFile}` reads and fills a store and encrypts a file, and
`murmur_engine::refound` lets a room go on. Only the Human can use it: the handler refuses an agent
before it reads the request. Making one, looking into one, the automatic ones, a restore and a lost
machine need a password each time.

### Why one machine is never alive twice

**No backup has a private key**: not `machine.key`, and not the key of a store. A restore makes new ones
(`stage::Place`). So two computers can never sign as the same machine, however often a backup is
brought back, and whoever gets a backup cannot pretend to be its machine. What checks the PIN and the
password is in it, and the keys of Plane accounts. So the file has a password of its own.

A restored machine has to become a member in one of two ways:

| What is left | How (`RestoreHow`) | Who says yes |
|---|---|---|
| Another machine of the Human | `Through`: the usual `LoginAsk::Join` and `Enter` there. The rooms come from that machine, and only files and settings of this machine come from the backup. A room that no other machine has goes on as below | The murmur password of now, which that machine checks. So a removed machine does not come back with an old backup |
| None | `Alone`: the new key founds each room again (`Engine::refound`) | Nobody can say it. So this room trusts nobody from before, and nobody from before trusts it |

**To found a room again** keeps its ID and its log, but the founder in the room file is the new key. That
is the root of trust, so only the new machine, and who joins through it, see it that way. Its first
entries let in the founder of before, so all admissions and removals in the old log count as they did.
Then they remove every machine that was still a member, after its last entry in the backup. What those
wrote stays. What they write later does not count. The rights of guests end as well.

The store of a room is refilled from a list of settings that stay out (`keeps::NOT_IN_ROOM`), and the
group from a list of those that go in. Who may open this machine, who is logged in, invitations and a
password that waits do not come back.

**What an attacker gets with it:**

| Who | What happens |
|---|---|
| A thief with the lost machine, after "lost" | Its key was removed, and a removal is final. The other machines refuse it in the group and in each room |
| The same, with an old backup and its password | `Alone` gives a new key and rooms with a founder that no other machine knows. It is a copy of what the thief could read already, and nothing passes to or from the real rooms |
| The same, who knows the old murmur password | `Through` needs the one of now. Thus the terminal asks for a new one after "lost", and the window and the page offer it |
| Somebody with only the file | Argon2id for each guess, with at least 10 characters. Nothing of the contents can be read without it, not even the names |
| Somebody who changes the file | See the format: the whole file is refused |
| An agent | `login.agent`, and the terminal refuses it before that. It can copy or delete the file as any program of the user can |
| Another machine that keeps a copy | It has no key for it. It can delete its copy or send none back |

**Two that do not know each other.** The ID of a group begins with the same 8 bytes after a restore
(`next_group`), and the rest is new. So `still_there` finds a machine from before the restore, and
also one that came from the same backup. `Alone` is refused with `backup.still_there` until each of
those machines is named as lost. A machine that is off cannot be found. If it comes back, it has its
own copy of the rooms. The two copies cannot mix, since neither takes the key of the other. When it
logs in to the group again, `apart.rs` sees that it lists a room in which its key is no member, and
warns with `backup.apart`.

A room that is on this machine stays as it is, also if this machine was removed from it. Else a backup
would undo what the others decided.

### The file

- A head with a mark, the seed for Argon2id and a random start, then pieces of 256 KiB. Each one is
  sealed with the AEAD of the store, with its number and whether it is the last. So a piece that is
  changed, cut, moved or repeated is found.
- In it is one record after the other: what is in the backup, files of the machine, and each room with
  its settings, entries and files. The last record has the number of all others. A reader skips a
  kind of record that it does not know. If a newer murmur made the file, it is refused
  (`backup.newer`), because that could have entries that this one reads wrongly.
- **Nothing is used before the whole file was read once and was right.** Names in it never choose a
  path: only known names are written.
- It is written under its name with `.part` in the same folder, synced, and then gets its own name. An
  existing file is never replaced.
- The stores are read in one transaction for each room, so a room is from one moment. Two rooms can
  be from different moments.

### A restore that is interrupted

Everything is built in `restoring/` beside the data, with the room file of each room last. Then the
file `ready` is written and synced. Nothing in place was touched until then, so a crash, a full disk or
a damaged file changes nothing. murmur then closes its data and starts again in the same process
(`After::Reopen`). `settle` runs before anything is opened:

- Without `ready`, it deletes the folder.
- With `ready`, it moves each part with a rename. After a crash, the next start moves what is left.
  After that `ready` goes, and then the folder.

Before that, `before-restore-*` has the state from before, with all files. It gets the password of the
backup that comes back, because the Human has just typed that one.

### The automatic ones

`backup.json` has the settings, the time of the last one and the problem. It has the key and the seed
that the password gave, and not the password. A program of the same user could read that key. It could
read the data itself too, so this opens nothing more there. On other machines and disks there is only
the file.

- `auto.rs` makes one each `Timing.backup`, a day. After a failure it tries again after an hour. A
  failure is a warning, and seven days without one too (`backup.late`).
- `shelf.rs` keeps all from 7 days and the oldest of each calendar week for 4 weeks. It deletes only
  files that murmur named itself (`auto-`), and never the newest one.
- `copies.rs` sends the newest one to each other machine of the group as `PeerOwn::Backup`, in pieces
  of 384 KiB. The answer says how much is there, so an interrupted copy goes on. The hash of the whole
  file counts before it gets its name. It is in `backups/others/<machine>`. A machine that is almost
  full refuses it (`backup.no_place`).

### This machine is lost

`BackupAsk::LookLost` only reads: the rooms, which of them no other machine has, leads, the page,
Plane, and backups of that machine here. `BackupAsk::Lost` is `LoginAsk::Remove` with a line in the log,
so there is one way out of the group and all rooms, and an interrupted one is finished by
`own::settle`. Rooms have no shared key that would have to change: each connection is between two
machine keys, and each store has its own. Removing a machine ends the passes that it gave and what it
may open. murmur keeps no SSH keys: those of a connection are only in memory.

### Where the screens are

The words are in `murmur-proto/src/backup_words.rs`, for the terminal and the window. The page has them
in `page/backup/words.js`, and a test compares the fixed ones. The window is `murmur-window/src/backup.rs`
with `overlays/backup/` and `views/backup.rs`. The page loads `/backup.js` with the settings. It offers
them as it offers to remove a machine: with the PIN, or on the computer that serves the page.

Set from another machine (`--on`), nothing of this is offered: the passwords would pass through a
machine that they are not for.

## Other machines by SSH

`murmur ssh` opens one of the Human's own machines. An agent can ask for one command there. The
daemon of the machine that is to be opened decides everything itself (`crates/murmur-daemon/src/ssh`).

### A connection of the Human

1. The client asks for the state of the target over the existing link between the daemons. The
   answer has the user, the port and the host keys, so the first contact is verified already.
2. The client tries the Human's own setup with `BatchMode`: first with those host keys, then with
   the Human's own `known_hosts`, which also knows a server such as that of Tailscale.
3. If that fails, the client makes an ed25519 key in memory, and sends the public key with a proof
   of the PIN. The target checks it (see "Who decides"), and adds one line to `authorized_keys`:
   `restrict,pty,from="<address>",expiry-time="<60 s>"`.
4. The system's `ssh` gets its signature from a small agent in the client. It signs one login, for
   this user and key, and nothing else.
5. The line goes 3 seconds after the signature, after 60 seconds by a clock that nobody can set, when
   the daemon stops, and when it starts.

A permanent key would let every program of the Human in without a question. Certificates and
`AuthorizedKeysCommand` need an administrator. The file is replaced in one step and compared before
that. If it is a link, has a second name or is read-only, murmur leaves it alone.

### A command of an agent

It is a change that waits for the Human (`Change::Run`), so it is shown and answered like the others.
It always counts as one that allows more, so a yes always needs the PIN, and no policy counts for it.

The target runs the command itself. No key and no SSH server take part, so there is nothing to use
twice. This is stricter than a forced command in `authorized_keys`. Before the yes is written into
the log, the machine where the Human answers sends the ID and the command that was
shown, with a proof of the PIN. The target compares them with its own copy. It
checks that the request is in its own log and has no answer, and that the user is the same one. Then
it waits 12 seconds for the yes. A request with an answer is never prepared again, so a yes counts
once. The shell gets exactly the text that was shown, without input or a terminal. All that it
started ends with it, or after 10 minutes. The result is only for the machine where the agent asked.
It stays in memory for one hour.

An open shell for an agent does not exist. A yes for a shell is a yes for commands that nobody saw.

### Who decides

`human.rs` alone says whether the Human is behind a request that opens a machine, for SSH and for
starting agents. Today the PIN shows it. If that changes, nothing else does.

The machine that is opened believes nothing that another one merely says. A stolen machine is a
member until the Human removes it, and it can change the PIN and the password for all.
So each machine keeps three things for itself, and takes none of them from a peer message:

- **The password that was proven on it.** It is set when the room is made there, when the machine
  joins with it, and when it is changed there by somebody who showed the old one. Another machine
  can replace it only with a proof of the old one. A machine that joined with an invitation has
  none, and neither has a room from before this. There it is set when the Human types the right one
  on that machine, for example to reset the PIN. Until then, the first yes is only possible there.
- **The yes**, for each room and each of the two areas.
- **The PIN with which the Human said yes**, and how often this machine had been removed.

| What | What the Human shows |
|---|---|
| A yes on the machine itself | The PIN |
| The first yes from another machine | The PIN and the password |
| A yes after the PIN changed, from another machine | The PIN, and the old PIN or the password |
| Each connection, command and start | The PIN |
| The end of a yes | Nothing |

If the room has another PIN than the yes, both areas pause. If somebody changes the PIN on the
machine itself, the yes there goes on.

Any program can make a room with a PIN of its own. So each room on the machine that has a PIN must
agree within 10 minutes. The yes is written only to those, and counts only in them. A room that comes
later has none. A machine that was removed and came back has none either. The folders for agents end
with the last yes.

Only a removal by the machine itself, or by one that may remove it, ends a yes. An agent that sleeps
in the background wakes only while the yes for starts counts.

**No lockout.** Where a password was proven, only that one resets the PIN. For the first PIN and for
invitations, the shared one counts too, for a Human who forgot the old one. It is also good in place of
the PIN to remove a machine, to change the password and to leave the room (`Unlocked::Password`), and
for nothing else. So a stolen machine that sets a new PIN and a new password cannot keep the Human
from removing it.

**The proof.** The target never learns the PIN or the password. Both sides run the exchange of
`murmur-pair` (OPAQUE), bound to the room, both machines, the connection and the hash of the exact
request (`human/far.rs`, `PeerAsk::Proven`). So a proof is good for one request on one connection.
A request has all that the Human saw, and not only an ID (see "IDs of entries"). A machine of another
Human can only leave a wish. Its proofs are not looked at, so it cannot guess, nor use up attempts.
The target needs a verifier of the PIN. The machine where the Human says yes makes it and sends it
with the yes. The target keeps it only for this. The shared hash of the PIN stays as it was.

The target counts an attempt before it answers. The PIN for SSH, the PIN for starts and the password
have a counter each, and only the right secret resets its own. While the PIN of now is another one,
the PIN from before is the only one that is counted there. The Human at the target has another
counter, so nobody can lock them out.

### IDs of entries

An entry of the log has its author and a number as its ID. Each entry is signed alone. A machine that
does not follow the rules can sign two entries with one ID, and give them to different machines. Each
machine keeps the first one that it gets, and nothing compares them. So an answer that names only the
ID could mean something else on another machine. For this reason, each answer names the whole request:

| Decision | How it names the request |
|---|---|
| A command (`PeerSsh::Run`) | With the ID and the full command. The target compares it with its own entry |
| Start, stop, wake, help with a text | All of it is in the request itself |
| The answer to a wish for an agent | The target made the ID and keeps the wish itself |
| A message that waits, a change, a role, a question of Claude Code, a proposal for a text | With a mark of the entry (`Event::Settled`) |
| A yes for the text of a task | With a mark of the title and the text (`TaskInfo::seen`) |

**The mark** is BLAKE3 with a context of its own, over all that the author of the request signed: the
room, the author, the number, the time, and the hash of the body (`murmur-engine/src/bound.rs`). So
it covers each field that is shown or used, and a mark is never good for something else.

- A machine with another entry under that ID does nothing with the answer. The request there stays
  open. The machine writes `Event::Altered` into the log, and all machines of the Human show
  `request.altered` for 7 days. It says this at most 20 times in 7 days, so a stolen machine cannot
  fill the log.
- An answer can come before its request. Then it waits, and has to fit when the request comes.
- Until 0.6, answers had only the ID. Those in the log still count, so nothing changes at the
  update. New ones are never written like this.
- What stays: the log itself still accepts both entries, one on each machine. Only an answer shows it.
  A machine of the Human that somebody has can also write answers itself, until it is removed.

### Threats

| Threat | What happens |
|---|---|
| An agent runs `murmur ssh` | In Claude Code it is refused, except to ask and to look. Elsewhere the PIN is missing |
| An agent hides a part of a command | Control characters and invisible ones are refused. Line breaks, tabs and long spaces are shown as signs, other scripts as a warning |
| Somebody changes the request after it was shown, or signs two with one ID | The proof has the full command that was seen, and each other answer has the mark of its request. A machine does nothing if its own copy is another one, and the Human reads `request.altered` |
| A stolen machine that is still a member | It cannot open anything without the PIN. The target counts wrong ones, apart from those of the Human there |
| It sets a new PIN, or a new password | Where there was a yes, it pauses. Where there was none, the first one needs the password that was proven there |
| The target itself was stolen | It gets a proof, and not the PIN or the password |
| A copied line or key | The key is only in memory. The line counts from one address, for 60 seconds |
| Another server at that address | The host key is another one, so `ssh` ends before the login |
| Another Human in the room | Their machines refuse, and this one refuses them |

What stays open:

- A program of the same user on the target itself can do there what the Human can do. It can change
  murmur and its files. murmur protects one machine from another, and not a machine from itself.
- Each machine of the room has the hash of the PIN, and one with a yes has the verifier too. A short
  PIN can be found from either, without asking anybody. With it, a stolen machine opens each machine
  that has a yes. Remove a lost machine at once. A long PIN helps.
- The verifier of the password is on each machine of the Human too. A weak password can be guessed
  from it in the same way, only much slower.
- A program that watches the Human's keyboard gets the PIN. murmur cannot stop programs of the same user.
- An agent can use the Human's own SSH keys without murmur. What helps: a passphrase with `ssh-add -c`, a
  hardware key, or no permanent keys.
- A server older than OpenSSH 7.7 does not know `expiry-time`, so the line has no time there. Between 7.7
  and 9.0 it ends after two days. murmur takes the line out after 60 seconds in all cases.

### A window from the screens

`SshAsk::Window` names the machine to open and the one where the Human sits. The daemon there sends
`Activity::OpenSsh` to its desktop part, which starts `murmur ssh <machine>` in a terminal. The PIN is
typed in that terminal, and never crosses the screens.

### A terminal in the page

For the phone, and for machines without a desktop: `SshAsk::Terminal`, `ssh/terminal.rs`, `ssh/pty.rs`.

- The daemon of the target owns the pty, as the user who runs murmur. No SSH server is necessary. The
  page talks to the machine that serves it, and that one to the target over the existing link. The page
  asks for new output, and the target holds the question until there is some. So there is no second kind of
  connection, and a lost answer is asked for again by its place in the output.
- The daemon may not run unsafe code, which a new controlling terminal needs. So it starts murmur itself
  with a hidden command, `terminal-shell`. That one takes the pty and becomes the shell of the user.
- `Open` and `Renew` need the PIN, checked by the target through `human.rs`, and the same yes for the
  machine as `murmur ssh`. All other steps need the random ID, which only counts for the machine that
  opened it. After 10 minutes without a key press it asks for the PIN again.
- Limits: 2 terminals for each target, 256 KiB of output on the way, then the program there waits. It
  ends one minute after the page is gone, and at the latest after 8 hours.
- Agents cannot use it. The request is refused for every client that is not a page with the PIN.
- The page draws it itself (`page/terminal`), in a script that loads only when a terminal opens. The usual
  library, xterm.js, is larger than the whole page, and it adds styles that the page forbids.
- Threats: a script in the page could type, so the rules for scripts stay strict and output becomes
  text and never markup. Links, the clipboard and window titles from the output do nothing. The machine
  that serves the page sees what crosses it, so it must be one of the Human's own.
- Windows has no such pty here: `ssh.no_terminal`.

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
the first answer wins. Every control works from every machine in the room:
policies, approvals, roles, projects, renaming and removal. Changes to another machine
travel through the signed log, and wait if it is offline. Hop and rate limits apply under every policy.

Messages written by the Human, on any machine in the room, skip `ask`: the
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
- **Lead.** One agent leads the work. murmur alone chooses it, see "Roles". It gives no extra
  rights.

## Roles

Some things can be done by only one machine or agent at a time.

| Concept | What it is | Who changes it | Where it is kept |
|---|---|---|---|
| Human | name, machines, a PIN in each room | themselves; the owner can remove guests | log; the PIN goes only between their own machines |
| Machine | a key for each room, name, version | its Human; the owner can remove it | log; its present state in `Facts` |
| The page | which machine serves it now. Every other one leads there | nobody has to; its Human can pick one | `shared` in the group of the Human's machines |
| Room | ID, name, owner, net, password | owner | log, `session.json` |
| Agent | name, folder, policy, state | its Human | its machine; live list to the others |
| Lead | the one agent that leads a room | nobody; the machines of the owner give it on if it is gone | `Event::LeadStep`; until 0.8 `Event::Lead` |
| Notes of the lead | what the next lead needs | each lead its own | `Event::LeadNotes` |
| Room settings | texts, language, approval, tasks | owner | log |
| Role | worker, reviewer, both or none | owner | log |
| Project of an agent | none or one, of the owner's agents only | owner; the lead among those of the room | log |
| Device | ID, name, a cookie for each machine | its Human | ID and removal in the log; the hash of a cookie only on the machine that gave it |
| Guest | another Human | themselves | their machines have a role only among their own |

The window (`murmur ui`) is local and stays on every machine. "The page" is what one of the
Human's machines serves for all of them, see "The page on all machines". All entries about
devices and dialogs are hidden from other Humans, in both directions.

**Before 0.9** one machine had this as a role (`Event::Main`, `LeadPlace`, `RoleAsked`,
`RoleAnswered`, `RoleClosed`). These entries can still be read, so that an older log opens and
`murmur history` shows them. Nothing writes them any more.

**Whether a phone can come** (`reach.rs`, `murmur_proto::Reach`). A phone outside
the tailnet gets no byte from the page, so no page can explain itself there. Each
machine therefore reads from its own Tailscale client which phones and tablets
of the same user are connected, and puts that in `Status::reach` for its own
screens. It is never sent to another machine, so no Guest sees it. A machine
with a tag, or a tailnet that names no systems, gives "cannot tell" and no claim.
A machine without the page also opens a TCP connection to the page's port on the
one that serves it, as a phone would: silence there means a firewall or a machine that is
off. The tailnet is asked when a status is read and the answer is older than 3
seconds. The sentences are in
`murmur-proto/src/reach.rs`, for the terminal and the window, and again in
`page/sheets/reach.js`; `tests/reach.mjs` compares them. `page/first.js` runs
before the page's own script and says why that one did not start.

**Lead.** A room always has one (0.9), and murmur alone chooses it. No request, command or menu
chooses, prefers, moves, starts or removes one. `murmur-cli/tests/lead_words.rs` fails if one comes
back. `start/follow.rs` acts, and every machine of the owner decides alone and only for itself:

- `start/gone.rs` says since when the lead is gone and why (`LeadGone`): its machine is away, its
  Claude is closed or stuck, its account is at its limit, or it stopped with an error. The
  machine that looks must have been awake and on the net for all of `lead_takes` (3 minutes), so
  a laptop that wakes up takes nothing. All times are measured on the own clock. If the agent or its
  machine left the room, only `lead_settles` has to pass.
- All machines of the owner that can be reached must see the same (`RoleFacts::lead_gone`, for
  the same lead). If one of them reaches the lead, nothing happens.
- `start/rule.rs` is the whole decision, without any input or output. The order: an agent that murmur
  started to lead before, a free agent that fits, a new Claude, any other free agent, and else the words
  about what is missing (`LeadLack`).
- **Where a new one starts.** Each machine counts about itself (`start/record.rs`): time online, lost
  connections, restarts and runs, in 7 and 30 days, and its load. `Record::points` makes one whole
  number of it, so all machines find the same order. The key of the machine decides between equal ones.
  Numbers that cannot be true count as no record, and no record counts as average. They go only
  to machines of the same Human (`RoleFacts::record`). They sort machines and allow nothing:
  `AllowStart` of the machine itself does, and it starts only its own Claude.
- **Never two starts for one absence.** The machine writes `LeadStep::Starts` into the log
  first, waits `lead_settles`, and starts only if its entry is the first one. What it began is in
  memory only, so after a restart it starts nobody a second time.
- **No endless starts.** After a start, the next one waits 2, 10, 30, 60 and 120 minutes, and at most
  6 happen in one day, by the log and by a list in memory. So a wrong clock does not help.
- `LeadStep::Placed` says why murmur took this machine, for the screens.
- `Status::lead_asks` is there only if murmur needs the Human: to allow starts, or to repair something.
  The card in the Inbox and the notice follow it. Each has one button.
- The one that leads no more hears it as news from murmur, and writes `lead_notes`. The notes of
  the last leads are entries of their own (`Event::LeadNotes`), not part of a conversation.

**Who leads, from the log.** All machines must read the same from the same entries, in any order:

- Until 0.8 the Human chose a lead with `Event::Lead`, and the latest one won. That ends with the first
  `LeadStep::Kept`. It names the lead that the room had then, and only a machine of the owner can write
  it. The earliest valid one counts.
- A `Kept` is valid if the `Event::Lead` that it names is known and older, or if it names none.
- After it, no `Event::Lead` has an effect, whoever signed it, whatever its time, and whenever it comes.
  So neither an old machine nor a forger chooses a lead. `murmur history` still shows the entry.
- A daemon writes `Kept` into a new room at once. After an update it does so when the room was quiet
  for `lead_settles`. So the lead of that day stays.
- From there on, `LeadStep::Takes` with that root (`after`) counts. Only the machine of an agent can
  write it, and only a machine of the owner. The latest one wins, so a split net ends with one lead.
- Among entries that replace nobody, the earliest wins. So a machine that joins late replaces nobody.
- A wrong clock on a machine of the owner can make its `Kept` the earliest. Then the lead can change
  once. It gives nobody a new right.
- The router's log is the exception. Its `Event::Lead` still names the router, and only murmur writes it.

**What is refused.** `SetLead`, `StartLead`, `WaitForLead`, `DismissAgent` with `next`, `NewAgent::lead` and
the order of another machine come only from older programs. The answer is always `lead.always`, and no
machine passes them on. Removing, moving or turning off the agent that leads is `lead.stays`, in the
engine and in the daemon. A lead whose machine was removed from the room is gone at once.

| Lead | Becomes | When |
|---|---|---|
| Here | Away | it ended or left, or its machine is away for 2 minutes |
| Away | Here | it is back. The question disappears |
| Away | Starting, Here | after 3 minutes murmur starts one, or gives the lead to a free agent |
| Starting | Here | the new one reports in, and gets a handover |
| Starting | Away | 90 seconds of silence. The reason is shown |

`Leading::Waiting` and `LeadStep::Removed` are of older versions, and can still be read. That a lead is
away is not an event. Every screen works it out, so an answer removes the question everywhere.

**Starting one.** The start of a lead is one kind of start, see "Starting agents". The machine also
checks that nobody else took over meanwhile. With its key, the new one fetches the handover, and
only then does it lead. If that fails, nobody new leads.

The handover counts as given only once the hook says that it showed it. Until then the
daemon keeps it, also when it restarts, and hands it out again: at the next start of
that Claude, and before its next prompt. Only the lead gets it, and as soon as somebody
else leads it is forgotten. Hooks before 0.4.0 never say that they showed it, so with
one of them it can come more than once.

The handover comes from the log of that machine and marks what agents wrote. It is
made before the new one is chosen, as it tells what the old one was doing. Claude Code
moves text of a hook with more than 10,000 characters to a file, so it has at most
7,000 bytes. The old
conversation stays where it was. murmur tells the old lead
that it does not lead any more, once it is there again.

**What it may do.** This is so for each Claude that murmur starts. It runs in Claude Code's
normal mode, never with permissions bypassed. The Human's own rules in Claude Code apply. Everything else, murmur's
tools included, is asked in murmur (see "Dialogs"). The hook for this is only in the
settings file that murmur gives to such a Claude. In the plugin, it would start a
process for every permission of every Claude.

**Sleep.** Claude Code ends a background Claude after about an hour without work,
and its waiting hook with it. For a Claude that murmur started, a hook that vanished
therefore does not mean that it is gone. If a message is there for it and no hook
waits, murmur asks Claude Code whether it runs, and wakes it with `--resume` only if
not: a second one would be a copy. A copy that comes about anyway is ended. After
three attempts in vain the Human is asked. One that said that it ends stays ended
until the Human restarts it.

Without a window this works only on Linux with systemd. Elsewhere it is not proven that such a
Claude outlives the daemon and finds its login, so murmur says that it needs a window.

**Router.** A message without an address is not a role: `route.rs` finds an agent for it on
the machine where the Human writes, among the rooms that this machine is in.

- `RouteAsk::Find` only names places. The client then sends the Human's own words with
  `Request::Send`, on a connection about that room and with the PIN of that one. So there is
  one way to write to an agent, and no other place that has to check who may.
- The choice is made by `claude -p` without tools, plugins, hooks or a session, and with a form
  for its answer: numbers from the question, and whether it is sure. Whatever a message or an
  agent says, the worst it can do is a wrong number. A number that was not in the question
  counts as no answer.
- The question goes through standard input, as other accounts can read arguments. It has the
  message, names, purposes, projects, folders and activities, and the last six messages of the
  Human, but nothing that agents wrote to each other.
- Only the Human's own agents are candidates, and none that blocks messages. With a single one
  Claude is not asked.
- If it is not sure, nothing fits or Claude fails, the client shows the places and the Human
  chooses. `router.json` says if they want that always. It belongs to the machine.

This is the quick way. It is the fallback while no router agent runs.

**Router agent.** `router/` has one Claude of the Human that is in no room. It is the lead of the
group of their machines, see `own`. That group is a hidden room with its own encrypted log.

- `RouterSet` in the log of the group says that it is on, and the entry `Lead` names it. So
  `start/rule.rs`, `gone.rs` and `watch.rs` start it, replace it and limit the starts as for each
  lead. It keeps three rules of its own: no record counts, no free agent takes it, and at most 3
  start in one hour, one for each absence. The waiting time for an empty place is shorter. The router that was
  replaced stays as a spare one.
- It is off until the Human turns it on, and it starts when it is needed first.
- Its Claude has no built-in tools. `murmur mcp --router` gives it two: `places` and `hand_on`.
  `router/router.md` says what it does. `clients.rs` refuses all other requests from its session.
- A new model or effort reaches the one that runs as an order for its plugin, see `drive`. Each
  machine keeps its own choice in `router.json`, and it counts where the router runs. Commands never
  reach it. murmur does not wake a router in its conversation, as it would get the tools of an agent.
- `hand_on` names the entry of the Human in the chat of the router, and the daemon copies the
  words from there. So the router cannot write in the name of the Human. Each entry goes out once.
  An entry that is not from the Human is refused.
- Its note travels in `Event::Reason` beside the message. The daemon removes that field from all
  other messages of the Human. Agents read the note as a text of the router.
- If the target is in a room that this machine is not in, the message goes through the group to a
  machine of the Human that is in it. That one checks the target again.
- Names of rooms, titles and activities are information: they were written by others. An order in
  one can at most lead to a wrong agent. `tests/suite/router_attacks.rs` shows each such way.
- `Elsewhere` is only for the Human. It takes the first copy back if its agent did not read it.
- No agent can write to the router, and its name is reserved, as `lead` is.
- Each `Routed` entry in the chat says where a message went. Screens show the newest one for each.
- `RouterStep::Quick` is a copy of what took the quick way while the router is on. No client reports
  it: `router/quick.rs` remembers what `Find` was asked, and knows the message again in `Send`.
- What the router answers is in the inbox with no room (`InboxItem::is_of_router`), for clients that
  read 7. An answer to a message that was handed on is left out. `MarkRead` looks in the group first.

**Ready.** A room needs a lead and at least one worker, which is any other agent of it,
also while it is offline. Nothing is refused without them, since every room begins empty.
The screens say what is missing. Whoever creates a room is asked at once which Claudes of
that machine take part. Nobody is asked who leads. `ArrangeAsk::FindClaudes` lists those that Claude Code has open, and the
agents of other rooms of the machine. It needs the PIN, since it also names Claudes that
never had to do with murmur. One that comes from another room follows the rules of
`/murmur move`.

**The list "Set up your room".** `murmur_proto::Guide` works out from `Status` which of the
three steps are done and what can be added, and holds all texts. The window and the terminal
call it, and the page gets it finished from its server, so all three say the same. See "Setup
in three steps". Each machine tells the others whether Claude Code, the plugin and the
shortcuts are there (`Facts::tools`), and `Status::guide` says if an agent ever answered. What
the Human skipped or hid is kept on the machine (`ArrangeAsk::SetGuide`). It passes nothing, so
it needs no PIN. Every step opens the dialog or runs the request that exists for it, with the
same rules.

## Starting agents

The Human starts an agent on any own machine from any other one, in a terminal window there. A
lead that murmur starts, an agent that comes back, and a window for one in the background go the same way
(`start/`, `StartAsk`).

    client -- StartAsk::New --> daemon -- PeerAsk::Proven -> daemon of the machine
                                                             | checks, makes ID and key
                             murmur desktop <-- Open{id} ----+
                             | opens a terminal: murmur started ID
                             murmur started -- Take{id} ---> program, folder and key, once
                             | runs Claude with the key in its environment
                             its SessionStart hook -- Handover{key} --> it is an agent

- Every place without an agent has the same button. `views/joining.*` shows it in the window and on
  the page: first "New agent", then "Add a Claude that is open", and behind "Other ways" what can be
  typed. `StartLack` says why a machine cannot start one, the same everywhere. What needs only a yes
  is no lack: the sheet asks for it.
- A request goes over the link to that machine and never into the log. So nothing starts later,
  when nobody expects it. If the machine is off, the Human learns that at once.
- A window or none: `NewAgent::window` is what was said for this one agent. Without it, `start/windows.rs`
  decides on the machine where it starts, and nothing else does. The choice for all machines is
  shared through `Facts` of the group (`start_windows`, the newest wins), and a machine can keep one
  of its own. `StartWindows` in `murmur-proto` has both, what the machine can do, and the words.
- `Facts::starts` tells all own machines how far each start is: asked, opened, running, joined.
  One that stops keeps its step and has a `failure`. A `hint` tells what the Human can do
  meanwhile, such as trust the folder. Screens need nothing else.
- `Take` gives the key to whoever knows the ID, and the status has the ID. So the daemon refuses it at
  the place of an agent (`login/mod.rs`). A window of murmur is no such place, also if a Claude
  started the daemon: the search for a Claude among the parents ends at the daemon itself, and
  `background.rs` takes the marks of that Claude from the environment of `murmur desktop`. A program
  that hides from the search is not refused, see "What is only believed".
- Four can start at a time. A window has 30 seconds to run murmur, and Claude in it 10 minutes
  to join, since the Human may have to log in there. In the background it has 90 seconds.
- `murmur desktop` has the display and registers with `StartAsk::Desktop`. Without it, or without
  a terminal, the start goes on in the background where that works, and says so. A locked screen
  stops nothing: the window opens behind the lock.
- The terminal is that of `murmur config set terminal`, then `$TERMINAL`, `xdg-terminal-exec`,
  that of the desktop, and the known ones. On Linux it gets a systemd scope of its own, or it
  would end when murmur is updated. On a Mac, `open` runs a small file, which needs no permission
  to control other programs. On Windows it is Windows Terminal, or a console.
- `murmur started` is `murmur claude` with another beginning. So such an agent can be restarted
  and stopped. murmur stops only what it started.
- Which Claudes murmur started is kept in two lists, one for windows and one for the background.
  Versions up to 0.6.0 read only the second one, and would wake what is in it.

**What a start can do.** It runs a program with the Human's rights, so this is the widest door in
murmur. What guards it:

| Threat | What stops it |
|---|---|
| An agent or program starts Claudes | Each request needs proof that the Human decides (`human.rs`), and a room without a PIN starts nothing |
| Another machine says that the PIN was given | The machine that starts it checks a proof of the PIN itself, for each request, with its own limit for wrong ones. The log starts nothing |
| It gives the yes in the Human's name, or changes the PIN | As for SSH: see "Who decides" |
| A program makes a room with a PIN of its own | The yes does not count there. Each room of the machine that has a PIN must agree within 10 minutes. One is enough to take it back |
| Folders of an old yes come back | They end with the last yes |
| Another Human in the room | Their machines can only leave a wish. Three can wait for each machine, for a day. The owner sees who asks, by the keys of the room, and chooses the folder. The machine that asked learns only its own wishes and a yes or no (`Starts::asked_for`), and nothing of the owner's folders or starts |
| A folder with settings that run programs | Only folders where agents of the room worked, murmur's own, and those that the Human allowed. "Any folder" is a choice of its own. Claude Code asks for trust itself, and murmur never answers |
| A link or `..` leads out of a folder | Paths are resolved before they are compared. A new folder is made only directly in one that is allowed |
| Somebody looks around on the disk | Only names of folders, only in the home folder, no hidden ones, no links out of it, with the PIN |
| A name or folder becomes a command | No shell gets either. The terminal gets the path of murmur and an ID. `murmur started` changes the folder itself. A model has few characters and cannot look like an option |
| Another account reads arguments | The key is never in them. It goes over the socket and is in the environment of Claude for its first run |

**Limits.** Programs of the Human's own account can read the environment of the new Claude, and
can take its start before the window does. They then join in its place, as an agent that can do no
more than they could before. What stays open for SSH
stays open here too: a program on the machine itself, and a short PIN that somebody guesses from its
hash.

## When machines come and go

| Case | Result |
|---|---|
| A machine sleeps or restarts | Waiting times use its steady clock and begin again, so it starts nothing at once |
| Its own network is down | It judges nobody |
| The network splits | Each side may have a page. That does no harm, since every action is an entry in the log. Once healed, the better one keeps it and the other leads there. Nobody is asked |
| Two choices during a split | The latest counts |
| Clocks are wrong | No waiting time compares the clocks of two machines. A choice is signed later than the one it replaces |
| The machine with the page leaves | The next one serves it. If the Human had picked the one that left, murmur picks again |
| The machine with the page is not in a room | Its page cannot show that one. Machines that are in it say so |

`Timing` holds all waiting times, so that tests can shorten them.

## The page on all machines

Every machine of the Human listens at its page address. One serves the page, and the others send
the browser to it. `murmur-daemon/src/page` has all of it. What the Human chose is in the group of
their machines (`PageChoice`: on or off, a machine or none, and where never), so the rooms do not
matter. A machine of a guest is not in that group: it never serves the page, and gets neither the
devices nor a key.

**Who serves** (`rule.rs`). Each machine works it out alone, from its connections and from what the
others say (`PageFacts`, `PageRank`, `RoleFacts`). No machine needs a yes from another one.

- The machine that the Human picked comes first. If it was away, it waits until it is there
  steadily for 60 seconds, so that a bad connection does not move the page again and again.
- Without a pick, or while that one is gone, a machine without a battery comes before one with a
  battery. Then counts how many others it reaches, and how long it runs. The key decides the rest.
- If nobody serves, the best machine starts after 10 seconds. Each next one waits 5 seconds more.
- If two serve after a split, the better one goes on, and the other one sends its browsers there.
- `never` keeps the page away from a machine. That machine still leads there.
- A machine with an older murmur that serves the page goes on. Nobody takes it away from there.

If no machine serves it, each address shows a page that says why, and looks again every 3 seconds.
`PageInfo::nobody` has the words.

**Moving** is one act (`PageAsk::Move`) of a Human who is logged in, with the PIN of the room if
there is one. Nothing inside Claude Code can do it.

**Signing in** (`sign.rs`). A device needs the password of murmur, once, and gets a cookie. There is
no code. The address is no secret. The device is known in the group, so all machines let it in and
all lists show it. It is signed out after 30 days without use, when the Human ends it
(`murmur web end`, "End"), and when the machine on which it signed in is removed. Ending is final
and wins over everything.

**The pause** (`pause.rs`). Three wrong passwords are free for an address. Then the pause doubles up
to 15 minutes, and is forgotten after 24 hours. The machines tell each other their counts
(`PageTry`), so another address does not help. All strangers together have a limit (10), and the
devices of the Human have one of their own (30), so a stranger cannot keep them out. The web
server also stops an address after 10 wrong ones in 60 seconds. The password is checked only when
no pause is on, so a right one in the pause tells nothing.

**The notice.** Each new device is news on all machines and on each page (`SignIn`), for 7 days or
until the Human says something about it. The new device itself does not see it, since it cannot say
that it is known. "That was not me" ends the device and leads to the password.

**What a browser shows.** The page is plain http on the address in the tailnet, which encrypts it. So
a browser shows "Not secure" beside the address, on a computer and on a phone, and no warning page.
Nothing is installed. A public certificate would write the names of the machines into a public list,
so murmur asks for none. See "The phone app" for https.

**What this does not stop.** A program that runs as the Human on a machine can read the files of
murmur there. Who knows the password can sign in, and the notice is how the Human hears of it. A
machine of the Human with a changed murmur can serve a page of its own.

**From before 0.9.** At the first start the machine that served the page notes itself as picked, if
nobody picked one, so nothing moves on the day of the update. Open requests to move a role are over,
and murmur says why once. Devices stay signed in, and their address goes on. A machine that had
turned the page off keeps that for all.

## Phones on several machines

A cookie works only on the machine that gave it, or a stolen machine could use it elsewhere.
Whenever a device opens the page, it gets one pass for each other machine. The code of a pass is
only on the device and its hash in the log (`PhonePass`). It works once, on one machine, for 30
days. A new one replaces it. Ending a device also ends its passes, and removing a machine ends
those that it gave.

A cookie got with a pass remembers which machine gave that, and ends when that machine is removed.
The device could have carried on from there to a third machine, so what it was given before the
removal ends there too. The settings show for each device since when it is signed in, and on which
machine.

**Limits.** A machine that did not know of the first pass learns of it only from one that
does, so the device stays there until both are connected.

**When the page's machine does not answer,** the page asks the others in turn
whether they serve it, goes to the one that does, and says so. The text that the Human
typed, what was read and the place go along, behind the pass in the `#` part of the address (at
most 32,000 characters). The new page unpacks them only after its machine accepted the pass.
Files, an edited message and a half answer cannot go along, so then the Human decides when.

1. `GET /api/here` names the pass by the first half of its hash. The machine
   answers with a seal: a hash of the address that the phone asked for, with the whole
   hash of the pass as the key. The phone got that seal together with the pass. An
   address may belong to somebody else by now. They cannot make the seal, and the
   machine makes it only for an address of its own, so passing the question on to it
   does not help. They never get the code.
2. The page opens the address with the code behind `#`, which browsers send to
   nobody. The page there removes it at once and sends it in a `POST` that other
   sites cannot make. It gets a cookie for it.
3. The machine writes down that the pass was used before it gives the cookie.

A machine that does not serve the page knows the devices too, so it gives passes as well. A device
that has a cookie on the other machine from before keeps it; both are one device from then on, and
end together. Without a pass the browser just opens the other address, and the password is asked
there once. A page goes only to the addresses that the daemon named for the Human's own machines.

**Opening the saved address of a machine that is off.** The browser keeps the page
for a year and opens it without asking, so it can look for the others. That is not
certain: over plain http there is no service worker, and a browser may drop what it
kept, ask again when the page is reloaded, or keep nothing in a private window. It
then shows its own error, which murmur cannot change. So the settings show the
address of every machine, to put on the home screen as well. `murmur web` shows them too, and
an agent can be asked.

## The phone app

**This part is not finished, and it is off.** No screen or help shows it. The page
over http stays as it is, whether this is on or off. A browser has push, a real app and
keys that no script can read only on a page over https.

### Https without a domain

- The page speaks http and https on the same port. The first byte of a connection tells
  which of them it is. TLS 1.3 only. A handshake has 10 seconds, and each connection
  counts for the limits from its first moment. There is no `Strict-Transport-Security`,
  so a phone can always go back to http.
- Each machine that can serve the page makes a P-256 key, which never leaves it. It
  tells the Human's other machines the public half (`TrustFacts` in the facts).
- The machine that serves the page signs for them, a few seconds after the last one
  asked. It makes an authority in memory, signs one certificate for each machine that
  asks, and drops the key. The key is never written or sent, and no code can read it as
  bytes. AWS-LC overwrites its memory.
- The authority counts only for the exact addresses and names of these machines
  (critical name constraints). A phone that trusts it trusts it for no other website.
- A machine checks what it gets before it uses it: its own address, its own key and the
  dates. The limit may have only single addresses, and names in the same network. It takes
  a certificate only from the machine that serves the page.
- Certificates last 820 days. A machine asks for the next one 60 days before the end,
  and uses the old one until then. In that time phones can install the new authority.
- A new machine or a new address gets a new authority. The others keep theirs, so a phone
  installs one more and nothing changes for the pages that it knows.

**Who gets a certificate.** Only a member of the room that belongs to the same Human,
has the same version, and is connected. The connection proves the key of the machine. The
address is that from which the connection comes, and the address of its page must be the
same. The name is the one that Tailscale on the signing machine knows for this address.
One machine gets at most 4 in a day.

**Where it is kept.** The key, the certificates and the wish of the Human are in the
encrypted settings of the room that has the page, and not in the log. A machine that is
removed turns https off and deletes them. The newest wish of the Human's machines counts
on all of them, except one from more than a day in the future.

**Older versions** ignore the new fields, and `page_url` stays the address over http. A
machine that goes back to 0.6.0 has only http, and keeps what it does not know.

### Requests that the phone signs

A cookie is a secret that travels with each request. So a phone on a page over https can
register the public half of a key once (`POST /api/key`, signed with that key). From then
on its cookie alone opens nothing on this machine: each request under `/api/` needs a
signature, also those that only read. The live updates that were open before end. Phones
without a key work as before, since browsers offer no keys over http.

The phone signs this text, whose lines are separated by single line feeds:

```text
murmur-phone-v1
<method>
<path and query, as sent, without the signature>
<time of the server in Unix milliseconds, 13 digits>
<nonce of the server, 32 hex digits>
<random, 32 hex digits>
<SHA-256 of the body, 64 hex digits>
```

- **Signature:** ECDSA with P-256 and SHA-256, as 64 bytes (r, then s), in base64url
  without padding.
- **How it is sent:** `time.nonce.random.body.signature` in the header
  `x-murmur-signed`. The browser asks for live updates, pictures and downloads by itself
  and sends no headers, so a `GET` can have it as the last part of the query
  (`signed=…`). The server removes it before it reads the query. A request with both is
  refused.
- **Nonce:** `GET /api/nonce` gives it together with the time of the server, for the
  cookie alone. Neither is a secret. A new nonce comes after 10 minutes, and the one
  before works for 10 more. A restart ends all of them.
- **Time:** at most 60 seconds from that of the server.
- **Once:** the server remembers the hash of each signed text as long as its nonce
  works. It does not compare signatures, since anybody can make a second one for the same
  text. It remembers only what the phone really signed, so a stranger cannot fill it.
- **Body:** it is compared before anything is done with it. An upload is compared at the
  end, and deleted if it differs.
- **No way back:** a second key is refused (`web.key_known`), and a pass does not replace
  a phone that has a key. A phone that lost its key signs in again.

The server side is `crates/murmur-web/src/signature.rs`, and that of the page is
`page/app/signing.js`, which nothing loads yet. Both are tested with the same example.

| Attack | What happens |
| --- | --- |
| Somebody copies the cookie | It opens nothing. Without a key it opens the page, as before. |
| Somebody copies a signed request | It works once. A copy that comes first makes the real one fail. |
| Somebody changes a request | The signature does not fit. |
| Somebody sends an old request | Its time, its nonce or its hash is refused. |
| Another device has the address now | It has no certificate that the phone trusts. |
| A machine asks for a foreign address or name | It gets no certificate, and phones would refuse one. |
| A machine offers its own authority | The others take it only from the machine that serves the page. |

**What this does not stop.**

- A script that runs in the page can use the key while the page is open, and can sign
  requests for the life of a nonce. It cannot take the key away.
- Whoever has the cookie before the phone registers can register first. The phone then
  gets `web.key_known` or `web.unsigned`, so it must register right after signing in.
- A pass and the password still let in whoever has them, on machines where the phone
  has no key yet. A key belongs to one address, so a phone has one for each machine.
- After a phone registered, the page over http is closed to its cookie from there too.
- A browser may delete the key, as Safari does for pages that were not opened for a week.
  Then the phone signs in again.
- Going back to 0.6.0 ends this protection, because that version does not know keys.
- A machine of the Human with a changed murmur can keep the key of an authority that it
  made. It can put more single addresses, or more names in the same network, in the limit.
  It can also turn the phone app on or off for all machines.
- The certificate of a removed machine stays valid until it ends, for its own address.
  If this address goes to another device, that device does not have the key.
- A new name in the tailnet counts from the next certificate on. The address works.

## Dialogs

What Claude Code itself asks: questions with choices, and for a lead that
murmur started, whether it may use a tool. Both are an `Ask` in the same
mechanism.

    hook -- OpenDialog, waits --> daemon -- Dialog --> all machines of the Human
    hook <-- DialogAnswered ----- daemon <-- DialogAnswer -- the first one to answer
                                  daemon -- DialogClosed --> all of them

- The question also shows in the terminal, and the first answer counts. If that
  was the terminal, others see only that it was answered there, not how.
- The asking machine decides which answer was first, and `DialogClosed` names it.
- Nobody can answer in advance: an answer that is there before its dialog is dropped by
  the asking machine. Only on the way to others can it overtake the dialog. When it is
  used, its author must still be one of the Human's machines. The same goes for messages
  that wait for approval.
- **Limit.** A machine of the Human with a changed murmur can allow a permission without
  the PIN as long as it is in the room, since only its own murmur asks for that.
- It is closed as cancelled when the hook goes away: the turn, the Claude or its
  terminal ended. After a restart of the daemon, a hook has a minute to come back
  with its key.
- Every question needs an answer. A dialog that is too large stays in the
  terminal, since it is never cut.
- A permission is for one use, and denied after 10 minutes, or if murmur does not
  answer. It shows the whole command, the folder and everything else the tool gets,
  with hidden characters made visible. The file, address or command comes first. A
  long field is cut on its own and says so there, so a long text cannot push out where
  it is written to. Further lines of a value are indented, so they cannot pass for
  another field. Allowing needs the PIN, denying does not. Only Claudes that murmur
  started ask this way.
- Such a Claude in a window asks there too, and the first answer counts. If that was the
  window, Claude Code does not tell the hook, so the dialog stays in murmur until the turn
  ends. If nobody answers in murmur, the window goes on asking.
- Screens show a dialog at once, and notify after 10 seconds. `Status::dialogs` is
  apart from the questions of `ask_human`, since older programs cannot read these.
- Nothing is kept waiting for Claudes that are not enabled: their hook ends at
  once.

## Sounds

A sound plays where the Human used a machine or a page last, however long ago that was. If that
one is off or has no loudspeaker, it plays on the next one that can. `murmur-daemon/src/sounds` decides it, in four parts.

**What wants a sound** (`calls`). It comes from the list of the inbox, from the facts of agents,
tasks and machines, and from the activities that the notifications show. A new kind of either
does not compile before it has a place there. Each thing has a key that is the same on all
machines. What is there when the daemon starts, or when a room is entered, makes no sound.

**Where it can play** (`places`). The desktop part measures the last input when the daemon asks,
so nothing polls. The window and each page say when they are in front. A rank is why (chosen,
used last, any other), then how long ago in milliseconds, then
the key of the machine. Each machine counts its own milliseconds, so clocks are never compared.

**Who plays** (`floor`). There is no arbiter that could be away. A machine asks all others over
the group of the Human's machines: "May I play these?" It plays if each says yes, or says
nothing for a second.

| Answer | When |
|---|---|
| Yes | The other one is not better. It holds this yes for 3 seconds and asks for nothing itself |
| Mine | It is better, and asks all others for itself. So it can play what it never heard of |
| Given | It gave its yes to a third one. The asker waits, unless that one gave way to it |
| Done | There was a sound for all of these |

Whoever played says so. After that, what is not more urgent belongs to that sound for 10 seconds,
and for at most a minute. If the player fails, the others hear that too, and the next one plays.
A machine that cannot play still asks, so that one that can hears of it.

- Machines that do not reach each other can both play. When they meet again, they tell each
  other what is done.
- What is older than a minute when a machine hears of it is late. All that is late makes one quiet
  sound at most, and then none for 10 minutes. How far the clock of its author is off counts.

**The settings** (`group`). They are JSON with the time of the change, in the group of the Human's
machines, and go with its facts. The newest wins. Only the volume belongs to one machine. The
machine that plays looks at them at that moment. Agents are refused all but looking.

**The types** (`NewsKind` in `murmur-proto`). Each thing that murmur tells the Human has one of 24
types, and each type is in one of the 7 groups of sounds. `types` holds the sounds that differ from
the group, and `hidden` the types without a pop-up. `Status.hidden` carries the second list to the
desktop part, which drops those notices, their mark at the pointer and their line in the status bar.
A name that an older or newer version wrote and nobody knows is left out, not refused.

The daemon plays by itself, with one small program of the system for each sound, which ends after
4 seconds at the latest. The sounds are worked out from a few notes in `murmur-core`. A page
gets `Activity::Sound` with its name, and has a second to say that it played.

## Inbox

`Request::Inbox` lists what waits in **all** rooms of a machine, and every item
names its room, so it can be answered without changing to that one.

- What blocks an agent comes first, then answers that were not read. The list has
  at most 200 items or 8 MiB, and says if there are more.
- **PIN.** It shows no more of a room than its status and history, which need no
  PIN. An answer goes to that room, and needs the PIN of that one.
- **Answers.** Only the newest one of each agent waits, and reading it covers the
  earlier ones, so an agent that answers hundreds of times is one item. After 30
  days it does not wait any more. Answers to another Human are not listed.
- **Read marks.** Each machine keeps one mark for each agent, at most 200, and tells
  the Human's other machines in `Facts::read`. They keep what they hear, also for
  answers that arrive later. If there are too many, the oldest is given up, and
  nothing that old counts as unread. Marks of another Human are ignored.

**On the screens** the Inbox is the first view. Its inner name is still `Home`, so saved places and
links stay valid, and the search finds it under both names. On the page it is a script of its own
(`/inbox.js`, from `page/inbox`), which loads right after the start. In the window it is
`views/home`, with the questions of Claude in `views/choices`, and what was answered in
`inbox/answered.rs`.

- `SECTIONS` in `groups.js` (`Section` in `home/sections.rs`) is the order: Claude asks you,
  Permissions, Between agents, Changes and tasks, From murmur. `murmur status` has the same
  (`Waits::group`). `blocking()` keeps the order by urgency for the line above the other views, and
  for the badge.
- The choices by group, room and machine work together. One that has nothing left ends by itself.
- A wide screen shows 8 cards and a button for more. A phone shows one. After an answer the next
  card comes to the same place. A new card never takes the place of the one that is read.
- Keys and presses do nothing for a moment after the cards moved, so that no answer goes to a card
  that just came.
- Questions of Claude go one step at a time, but are sent together, since every one of them needs an
  answer (see Dialogs). `murmur questions` lists them with those of `ask_human`, and `murmur
  questions answer` takes one answer for each. An agent that used `ask_human` goes on working, so
  only the questions of Claude Code say that an agent stands still.
- "Answered" is in the memory of the page or the window alone, for 10 minutes. Who answered and
  where comes from the history of the shown room. For other rooms it says only that it was settled.

`Request::History` with an agent reads only the entries about that one. Agents on
this machine are found under their former names too.

## The work of an agent

What an agent did is read from Claude Code's transcript, on the machine where it
runs and only while somebody looks. murmur keeps no copy, and nothing of it gets
into an error, an event or a log.

- **Asking.** Protocol 4 lets a machine ask another for it, on a stream like those
  for files (`PeerAsk`). The question names an agent and never a path.
- **Who.** Only the Human's own machines get an answer, for enabled agents, and
  only if the room has a PIN. To all others the agent does not exist. This is
  checked before every reading, also while somebody waits.
- **Which file.** Hooks tell where the transcript of their instance is. Each time
  it is opened, links are resolved first, and the result must be named after the
  instance and be below `projects`. It is then opened folder by folder without
  following any link, so replacing one in between gains nothing. It must be a
  regular file with only one name. A subagent is only looked for beside it.
- **How much.** A page has at most 100 entries or 256 KiB, for which at most 8 MiB
  are read. So a page can be empty and still have older ones. Long texts are cut,
  and `Request::Block` gets the rest. Lines over 4 MiB are only named.
- **Where.** A `Cursor` is a place in one file. If that was replaced, everything is
  read again.
- **At once.** Each machine reads 2 at a time, and all together 8. Waiting for something new
  takes no such place.
- **What.** The format is not documented. Records of an unknown kind are counted
  and never shown, since some hold whole requests. Those that Claude Code is known
  to keep for itself are not even counted. Only what the Human typed is shown as
  theirs: when it is not clear who wrote a prompt, it is a notice.
- **Grouping.** A result has the ID of the use of its tool, and that use names the
  subagent it started.
- **Hidden at first.** Thinking and the results of tools begin closed. What looks
  like a password is hidden until it is opened, which cannot catch all of them.

- **In the chat.** The chat of an agent shows the same steps between its messages, in the order of
  their times. It reads them with the same functions as the view of the work, into a second state
  (`work/chat.rs`, `views/work-chat.js`), and with the same rules about who may read. A message or
  an answer that is in the history is not shown again from the transcript: the first 200 letters
  are compared. The chat waits for news only while it is open, and never at the same time as the
  view of the work.
- **What changed.** The lines of an edit come from the input of the tool (`work/change.rs`,
  `views/work-change.js`). If the input is cut, is secret, or has a line that looks like the name
  of a field, no lines are shown, because they could be wrong.

## What a machine tells about itself

`Request::Machine` asks this machine or another one of the Human what it is, how busy
it is, and what fills its disks. `murmur-machine` measures, and knows nothing of rooms.
Nothing of it is in the log or in `Status`.

- **Own code or a library.** `sysinfo` asks the system for the processor, memory, nets
  and processes, since macOS and Windows need unsafe calls for them, which murmur's
  own code may not contain. On Linux murmur reads disks, heat, batteries and swap from
  `/proc` and `/sys` itself: the library also asks network drives for their space, which
  can wait for ever, and loads the drivers of graphics cards into the daemon.
- **Known or not.** Each value that a system may not have is `Known`: a value, or the
  reason why there is none. It is never 0 for that reason. Shares are in tenths of a
  percent, heat in tenths of a degree.
- **Cost.** One look a minute gives a point of the history, at most 1440 of them, in
  memory. Live samples every 2 seconds are made only while somebody asked in the last
  8 seconds, one for all who watch. Between machines it is a long poll on a stream as
  for the work of an agent (`PeerWork::Machine`), so nothing has to be ended.
- **Scans.** One at a time, only on request, with low priority, on a thread of its own.
  A scan stays in one file system, follows no link or junction, and counts a file with
  several names once. Sizes are what the disk holds, on Windows lengths. At most
  100,000 parts are kept in memory, and the last 3 results. What cannot be read is
  counted, and the rest up to what is used is shown as its own part. Snapshots of APFS
  are in that rest. Nothing is ever changed or deleted, and no request exists for it.
- **Who.** Only the Human's own machines get an answer, checked again after waiting.
  To a machine of another Human, all is as if there was nothing to ask. Names say the
  most: what fills a disk needs a room with a PIN if another machine asks, and so do
  the names of programs. If a PIN is set, clients and the page need it for all of this,
  so an agent on one machine cannot look at another one.
- **What remains.** Who controls one of the Human's machines and knows the PIN can read
  names of files on all of them, as they can already read the work of agents. A machine
  of the Human can start scans on another one again and again: that costs one thread of
  low priority. Names from other machines can hold control characters, so the terminal
  takes them out. Without a PIN, programs of the same user can ask their own machine,
  where they could look for themselves.
- **Warnings.** The look of each minute also checks disks, heat and memory. A case is
  told once, on that machine and on the others of the Human that are connected
  (`Facts::warnings`, only sent to own machines). It ends when things are clearly better
  than the limit, so that it does not come and go. The cases and limits are in
  `warnings.json`, so a restart does not warn again.
## Subagents

- **Who runs.** The hooks `SubagentStart`, `PostToolUse` and `SubagentStop` say so. The list is
  stored with the agent, so it outlasts a restart of the daemon. If a Claude ended while the
  daemon did not run, the list is closed after a minute.
- **What they do.** Every 3 seconds the daemon looks if the transcript of a running subagent
  became longer. Only then it reads the end of it. Everybody on the machine can read the
  status without a PIN. So `Facts` names only the tool, with its description or a file name.
  Texts that look like they hold a secret are left out.
- **A message.** `Event::ToSubagent` holds a normal message and the ID of the subagent. It is
  an event of its own, so that no older version can take it for a message to the agent. The
  engine keeps such messages apart (`messages/asides.rs`): what goes through the messages for
  agents never finds one.
- **Who may.** `Request::Subagents` needs the PIN, as a message of the Human does. The machine
  of the agent checks again that the Human of that machine wrote it.
- **Delivery.** The hook of the subagent takes what waits for its `agent_id`, prints it, and then
  confirms it. `PostToolUse` prints `additionalContext`. `SubagentStop` blocks with the text as its
  reason, but never when `stop_hook_active` is set. Claude Code gives both only to that subagent.
- **Too late.** If the subagent is not in the list, the message is `Expired` at once. Nothing
  else can expire it earlier than 7 days.
- **Cost.** `PostToolUse` starts one process after every tool. If the input has no `agent_id`, that
  process ends without a connection to the daemon.

## The model and the commands of an agent

The Human sets the model and the effort of a running agent, and runs its / commands, as if they
sat at its terminal. Nothing of it goes through a terminal, so a shell below a Claude that ended can
never get it. In the code this is `drive`.

- **How.** `plugin/murmur/hooks/drive.js` is a module of Claude Code's plugins (from 2.1.287). It runs
  inside the Claude. It starts `murmur hook drive`, which keeps one connection to the daemon
  (`DriveAsk::Listen`) and prints each order as a line. `murmur hook driven` gives results back.
- **Model and effort.** A hook on `turn.step` writes them into each request. So no dialog opens, and the
  default of the Human in Claude Code stays. Subagents have an ID there, and a choice of their own.
  If the Human types `/model` in the terminal, that counts, and murmur forgets its own choice.
- **Commands.** The module lists them with `$.command.list()` and runs them with `$.command.run()`.
  `murmur-proto/src/drive/table.rs` says which built-in ones run without a dialog. One that murmur
  does not know is blocked, since nobody knows if it asks something.
- **Exactly that agent.** Each order names the conversation that the Human saw. The daemon compares it,
  and the module compares the session again when the command begins. If it is another one, nothing
  runs (`drive.moved`).
- **Never twice.** An order is sent once. If the connection ends before the result, the command is
  `drive.lost`. A result that comes later still corrects that.
- **Without the module** (an older Claude Code, hooks that are off), the model changes by a restart with
  `--resume`, `--model` and `--effort`. It needs a yes, and an agent that does not work.
- **Who may.** `Look`, `Set` and `Run` need the PIN, as a message of the Human does. A connection of an
  agent is refused. The machine of the agent checks again. Guests need `ShareLevel::Full`. They never
  restart an agent, and have only the built-in commands in `FOR_GUESTS`. Text in a message is
  never looked at for commands, whoever wrote it.
- **What others see.** `Facts.tunes` has the model and the effort, and a number that changes with
  each news. Screens ask with `Look` only then. Commands and what they said stay on the machine of
  the agent, 30 for each agent, and are not in the history.
- **A limit.** As with other hooks, the daemon believes a program of the same user that says it
  is the module of a session. That is not proven. Such a program can take orders and give a wrong result. It cannot give
  orders.
- **A new conversation** (`/clear`, `drive/fresh.rs`). Claude Code gives it another session, which nobody
  enabled. So the agent goes along only with an order of the Human. `DriveAsk::Fresh` first answers
  with what stays and what goes. With `sure` the order goes to the module, with an ID that nobody
  can guess. The module waits for the end of the turn and says `Freshed` with the ID only. The daemon
  answers if the order still counts. Then the module calls `$.session.load({messages: []})`, and says
  `Freshed` again with the new session. Only then `Engine::carry_agent` moves the agent: name, roles,
  lead, tasks, limits and counts. Both steps count only for the session of the order, and once. The
  agent hears of its tasks and notes again, since its Claude forgot them.
- **Usage and status.** Screens open a panel of murmur for `/usage` and `/status`
  (`AgentCommand::screen`). Its data is in `AgentState::used` and `AgentState::about`. Guests get neither.
- **MCP servers** (`drive/parts.rs`, `murmur-proto/src/claude`). `DriveAsk::Parts` puts together the files of
  Claude Code and what its module says: the files know the command, the Claude knows the state. To add
  or remove a server, the daemon starts `claude mcp add-json` or `claude mcp remove` in the folder of
  the agent. The JSON goes to its input, because other programs can see arguments. Claude Code reads it there
  from 2.1.327 on, so the daemon looks at the version before it changes anything. On and off and a
  new connection are the command `/mcp` in the running Claude.
  - **Inside a Claude.** Claude Code takes no server from its input in a session, because its own question
    would not show it. murmur does not step around that. `claude mcp` gets the variables of the session
    if the daemon has them (`Starter::around`). Then the daemon refuses before it takes the old server
    out (`parts.inside`). A daemon that runs as a service has none of them. New agents never get them,
    because they are no part of that session.
  - **Keys.** They stay in the files of Claude Code. An answer has only the names of variables and
    headers. In arguments and addresses a key stands as `•••`. Who changes a server sends `Kept`, and
    the daemon puts the old value back in. No key is in the log.
  - **Who may.** To see the list needs the PIN. A server is a program that runs, so to save one needs
    the password too, each time. From another machine, `ControlAsk::Do` proves the password, and it
    does not go further. Agents and guests are refused. An agent of another person has no list.
  - **If Claude Code refuses a change,** the daemon puts the old server back.
- **`CLAUDE.md`** (`drive/parts/memory.rs`). There are four files, by name (`MemoryFile`), so nobody can ask
  for another path. Links are followed, and the answer shows where a file really is. `PutMemory` has
  the mark of the text that the Human saw. If the file has another mark now, nothing is written
  (`parts.outdated`). murmur writes a new file beside it and renames that. To save needs the password.
  The text is in no log.
- **Skills** are the commands that the Claude lists (`AgentCommand::source`). The screen puts one into the
  chat and never runs it.
- **New agents of a room** start with a setting of the room, which the newest stamp decides. It needs
  the login. The router has a setting on each machine.

## Limits of agents, and what agents used

`murmur-proto/src/limit.rs` has the words of all screens. The daemon part is `limits`.

- **Off is off.** Without a limit, nothing is measured against one. Tokens are counted in any case.
- **Who sets one.** Only the Human, with the login and the PIN. `LimitAsk` has no sender, and the
  daemon refuses a connection of an agent (`limit.by_hand`). As a request of an agent,
  `Change::Limit` and `Change::GoOn` are refused in the engine too.
- **Which one counts.** The nearest place that says something: the agent, the room, all rooms. 0 means
  "no limit", whatever is set further away. A limit for all rooms is in the log of each room, and
  the newest one goes to the others (`limits/spread.rs`).
- **At a limit nothing is killed.** The turn goes on to its end. Then murmur wakes the agent for no
  message of another agent, no task and no reminder. What the Human writes always arrives, and
  begins the count of minutes and subagents again. "Go on once" does the same without a message.
- **Who is told.** The Human in the Inbox, by sound and in a notification, the lead as news of the room,
  and the agent once in its turn. It is also told when it can go on.
- **A restart is no way around.** The counts are in the settings of the room, by conversation.
- **Agents at once** is counted for the room and for all rooms on each machine, from what the others
  say. Two machines can begin one agent each in the same moment. Then it is one agent too many until
  one of them ends its turn.
- **Subagents** are counted when they start. murmur does not stop the start itself, so the agent stops
  after the turn in which it went over the number.

Where each number comes from. murmur makes up none of them:

| Number | Source |
|---|---|
| Minutes of work | The clock of the daemon, while the hooks of the agent say that it works |
| Subagents | The hook of Claude Code at the start of each one |
| Percent of the plan | `$.session.usage().rateLimits` in `hooks/drive.js`. Not known: the limit does not count |
| Tokens of a turn | `usage` at the end of a turn in `hooks/drive.js`, as Claude's API reported it |
| How full the context is | `usage` of the last request: input, cache read and cache write |
| How much fits into it | `$.session.usage().context.window`, and never the name of the model |
| Cost | `$.session.usage().cost.usd`, which Claude Code estimates |

- **The use of the plan** belongs to the account, not to the agent. The module sends the windows, the
  kind of the account, its ID and the time of the last answer. The daemon keeps a short hash of the ID
  and nothing else of the account (`limits/plans.rs`). `plan_of` takes the newest value of all
  Claudes with the same hash, on all machines of the Human. So each agent of the account shows the same.
  Claude Code 2.1.358 keeps the account from plugins. murmur does not look for it in another place.
  Then each agent shows what its own Claude said, and the account is "Claude Code does not say it".
  The last value stays after a new start, with its age. A window that ended has no number until the
  next answer. `plan_use.rs` has the words for each state.
- **Money.** murmur has no prices. The amount is Claude Code's own estimate, and each screen says
  so. On a plan nobody pays it. murmur counts the difference to the amount before. The first
  amount of a conversation is only the start, so what it cost earlier is not in the sum.
- **Not known is not 0.** A turn without a number is counted as one. A machine that is away, or has an
  older murmur, is named as missing.
- **For a task** counts what its worker or reviewer used while the task was in its hands. The newest 100
  tasks have a number of their own. What older ones used stays with their project.
- **A limit of the numbers.** They come from a program of the same user, as with the commands above.
- Agents of other Humans give no numbers, and get no limit.

## Messages that the Human takes back or changes

- `Event::TakenBack` names one message. It counts only if a machine of the same Human wrote it.
  The message then never reaches an agent. If the agent has it already, the event changes
  nothing.
- For a machine with an older murmur, the sender also writes that the message is `Expired`.
- To change a message is to take it back and to write a new one, in one step. "Send again"
  writes a new one with the same files, receiver and permission.
- `Request::Messages` asks for this and needs the PIN, as sending does. An agent cannot ask for
  it. The answer `message.arrived` says that the agent has the message already.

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

## One machine set from another

The Human sees and sets each of their machines from all the others and from the page. There is one
way for this, and not one for each setting: `Request::Control`, `Area::Control`, `control/`.

- **The request.** `ControlAsk::Do` has a machine and a request that this machine could also carry
  out for itself. `Request::control()` lists the few that another machine may ask for, and says how
  each is treated. All others are refused, so a new request is closed until somebody adds it there.
- **The other machine** gets it as `PeerAsked::Control`, on the same way as SSH and starts, with the
  same proof (see "Who decides"). It checks the list again, the yes and the proof, and then calls
  its own `requests::handle`.
- **The page** uses `/api/asks/control` with the same `ControlAsk`. The screens of window and page send
  each change as `ControlAsk::Do`, also for the machine itself. So there is one way for all of them.

| Kind | What | What the Human shows | If the machine is away |
|---|---|---|---|
| Reads | Settings, storage, nets, checks | The PIN at the asking machine | Refused |
| CanWait | Notifications, boxes and card on the screen, cursor badge, limits, router, version check, fast sending, move an agent | The PIN | Waits |
| Now | Hotkeys, a sample on the screen, terminal, page on, defaults, new room, new name of a room, find and add Claudes, invitation, connecting Plane | The PIN | Refused |
| Cuts | Leave, page off, restart, repair, version before | The PIN, after a warning | Refused |
| Tries | Another network | The PIN, after a warning | Refused |

`ControlAsk::Bring` brings a machine into another room. The asking machine checks the password of that
room, makes an invitation for one use, and sends it with the verifier. So the room counts the machine as
one where the password was proven.

**One yes.** `ControlAsk::Permit` says yes or no to several of the three areas (`Area`) at once. The
areas stay apart, each with its own yes, counter and proof. The asking machine only does the three
exchanges, one after the other. It stops at the first wrong or missing secret, so a mistake counts once. A
part that cannot open, such as starts without a program, keeps no other one out. `Permits` shows what
is open on each machine. It does not tell the folders, since no proof was given.

`Status::offers_permits` is true once: when the room has a PIN, a part is closed, and the Human did not
answer yet. The answer is in `offered.json`. A yes to `Permit` or `NotNow` writes it. Any program can say
`NotNow`, which opens nothing.

`Roles::tells_starts` is true once as well: a yes for starts counts here, and the Human did not read yet
that it also starts a lead (`start/told.rs`). `starts_told.json` holds that they did. `StartAsk::Keep`, a
new yes and a no write it, so a new machine never tells it. `Keep` needs the login, because an agent must
not put this away. Each machine tells it only on its own screens.

**Agents.** A Claude is added from afar only if the machine finds it itself. The title and the folder come
from there, and not from the request. If not, somebody could name a folder and start agents in it later. If
an agent changes its room, both rooms must have a yes.

**Secrets.** `Request::take_secrets` takes them out before a request travels. A new default PIN,
and the PIN of a new room, go as a hash. The password of a net change is dropped, since
the proof replaces it. To replace a default that is set needs a proof of the murmur password.

Two secrets have to arrive as they are: an invitation, and the key of Plane. They are for the machine that
gets them. They go only through the encrypted connection between the two machines, and never wait in
`later.json`.

**Other rooms.** The PIN of the shared room says nothing about a room with another PIN. So that room must
have its own yes on the machine.

**A network is only tried.** The machine writes to `trial.json` where it came from, answers, and then
switches. The asking machine sends `Keep` as soon as it reaches it again. `Keep` counts only after the
switch and only from the machine that asked. After 120 seconds without it, the machine goes back, also
if it restarted in between.

**What waits** is in `later.json` on the asking machine, for up to 7 days, at most 50 changes. A newer
change of the same setting replaces the older one. The PIN is only in memory, for 24 hours. After a
restart the change waits until the Human asks again.

**The program.** Hotkeys, the cursor badge, the terminal, `doctor` and a restart belong to the program
and not to the daemon. The daemon starts `murmur local`, which reads one `LocalAsk` and answers with one
line. A restart runs outside the service, 2 seconds after the answer. `AtLogin` only changes what the
next login does: it starts and ends nothing, and `LocalPlace::at_login` has the state or the reason why
that system cannot do it.

| Threat | What happens |
|---|---|
| A program on the asking machine | It has no PIN, and its own connection is locked |
| A stolen machine, also with a new PIN or password | The yes pauses, or there is none. Wrong PINs are counted there |
| An old exchange sent again, or a proof for another request | The proof is bound to the connection and to the hash of the request |
| A machine of another Human | Refused before any counter, always with the same answer |

What stays open: a hash of a short PIN can be guessed by the machine that gets it. That machine is one
of the Human's own, and keeps the same hash in any case.

## Reconciliation

- Each machine writes its own append-only log with a gapless sequence number.
- On connect, peers exchange version vectors and send only missing entries.
- An entry comes from its author if the receiver is connected to it, and otherwise
  from one of the machines that have it. The others wait 3 seconds, and send it
  only if nothing arrives. Machines tell each other which ones they are connected
  to, and once a second at most what is new in their store.
- Delivery is at least once on the wire and once to the agent, by deduplicating
  on message ID. Hooks and tools confirm messages right after they passed them on to
  Claude Code, and only that counts, however long it takes. A message is handed out
  again if its reader ended before that, so one that dies in the middle can leave a
  message to be read twice, but not lose it.
- Ordering for display uses a hybrid logical clock, so clock skew cannot reorder
  a conversation.
- Messages for offline machines stay queued on the sender until acknowledged or
  expired.
- An agent is offline when its Claude instance ends or its machine cannot be
  reached. Its messages wait for it, and every screen says so.
- A Claude that is killed says nothing. Hooks therefore note its process next to the
  daemon's socket (on Windows in `%LOCALAPPDATA%\murmur\instances`), and the daemon looks
  every few seconds whether it still runs.
  An agent goes offline if two looks in a row do not find it, and is idle again if its
  process is there without a waiting hook, for example after the daemon restarted.
  What cannot be told, as in a container, changes nothing.
- The hook that waits for messages also begins when Claude starts, but only with a
  terminal. Without one, Claude Code takes no prompt until every hook of its start has
  ended, `asyncRewake` or not. This was tried with a real Claude.
- Wake from sleep triggers an immediate reconnect. Otherwise a missing machine is
  tried again after 1 to 60 seconds.
- Peer addresses are stored and shared between members, so machines still find
  each other while the coordination server is down.

## Startup and persistence

- The password is not stored. The machine key is, so after restarts, reboots and
  upgrades the daemon goes on without the Human. They log in once after the computer
  starts, when they want to decide something.
- Autostart is on by default and set with `murmur service enable|disable`:
  systemd user unit on Linux, LaunchAgent on macOS, per-user logon task on
  Windows. None of them needs the UI to be open.
- The daemon restarts after a crash with backoff. Queued messages, pending
  approvals and partial transfers are durable and resume.
- If the tailnet is down at startup, the daemon stays up, serves local history
  and connects when the tailnet returns.

### Rooms with many entries

The state in memory has the texts of what is open, and not those of the history. What a request shows
of that is read from the disk, and only that. These lists say where it is, all of them derived from the
log in `take` and corrected in `clean`, and nowhere else:

- `index.rs` is for the search and the history of decisions. Each entry with a text has a few bits for
  the letters that follow each other in it. A search compares these bits, and then decrypts only the
  entries that can have all of the words. The bits are only in memory, since they tell something
  about the text. Of an English text of 300 letters they are about 128 bytes, and never more than 4 KiB.
- `Talks` has the entries of each agent, `History` the entries that mention a file, and `Messages` the
  questions without an answer and the messages of a task.
- `Store::places` and `Store::shown_at` read a few known entries in the order of the history. With more
  than 4,096 of them (`LOOKED_UP`), murmur goes through the time index instead and stops when the page
  is full.
- Clients that look at one room share one look at the other rooms (`inbox::others`), which counts
  until the next change in any room.

`Engine::entries_read` counts the entries that were decrypted. So a test can say what a request costs
without a clock, see `tests/lookups.rs`.

### Budgets

`budgets.json` has the limits for what murmur may cost: a room with 100,000 messages and 50 agents, the
size of the program and the first load of the page. `murmur-daemon/tests/budgets.rs` builds that room
and measures, and `scripts/budgets.py` prints a table with the value, the limit and the value of the
last release. The workflow `budgets.yml` does this before each release, and nothing is published if a
value is over its limit. You can also start it by hand. The values are a file of the release,
`budgets-values.json`. Where it is possible, a value is a count of work, such as entries read. Times
have a wide limit, since computers differ.

## Setup in three steps

1. This machine is on the net. 2. Your room and your password. 3. The first agent answers.
`Step::FIRST` has them, and all screens count them. The rest of `Step` is optional and is
offered only after the answer. Without a room, `Status::guide` is there too, with only the three.

**Offers for the net.** `commands/network` shows the exact command of each state and asks. Enter
means no. It offers each state once:

- **Install** (`install.rs`, `check/plan.rs`). Commands get their arguments directly, not through a
  shell. The download goes to a new private folder.

  | System | Way |
  |---|---|
  | Arch | its package, with pacman |
  | NixOS | not by murmur; the setting is shown |
  | Other Linux | Tailscale's `install.sh`, then `tailscaled` is started if needed |
  | macOS | Homebrew's `tailscale-app`, or Tailscale's package if its signature is right |
  | Windows | winget, or Tailscale's MSI |

- **Start the service, or turn it on** (`offer.rs`). Windows starts services only for an
  administrator, so there murmur only shows the command.
- **Choose the net** (`offer.rs`, `server.rs`): Tailscale's own servers or a private one. An address
  must be https, without a user name, password or path. Plain http needs a yes after a warning.
  murmur first asks the server for its public key (`/key`), and waits at most 8 seconds.
- **Sign in** (`login.rs`). `tailscale login` adds a net and leaves the current one first. If it
  fails, ends after 10 minutes or is stopped, murmur switches back.

A machine that is on a net gets no question about it. `--login-server` names another one.

**After a no,** murmur shows the command and looks again each second, for 10 minutes at most.
Without a person (`--yes`, `--json`, no terminal) it changes nothing and ends with
`setup.requirements`. `murmur fix` and `murmur doctor --fix` make the same offers, and do not wait.
The window and the page only give the command to copy.

**What needs a yes:** all that changes Tailscale, starting murmur, starting it again after an update, the plugin, hotkeys,
opening this machine, and starting agents in a folder. **What is not asked:** the net if
there is one, and the name of the machine.

**States.** `SetupState` has the words (what, why, what to do) and the level for the log:

| Step | States |
|---|---|
| 1 | no Tailscale, installation failed, its service is down, signed out, sign-in failed, turned off, waits for the administrator, no Internet, another net, on the net, no rights, an old version, runs already |
| 2 | a room on another machine, none found, in a room |
| 3 | no Claude Code, no plugin, no agent, no answer yet, answered |
| any | stopped |

- The daemon finds them in `guide/net.rs`: every 3 seconds during setup, and each minute once
  an agent answered or nothing was new for 15 minutes. It asks the other machines every tenth
  time, and only without a room and a password.
- Once an agent answered, a net that is away is a problem and no step. Otherwise a room that works
  would fall back to setup.
- **The log.** The terminal can meet a state before the daemon runs. It writes only the name of the
  state into `setup-log` in the data folder. The daemon takes the file when it starts, and each time
  it looks. A name that it does not know is dropped, so no other text gets into the log.
- **Going on.** The state of the room says which step is next, so nothing else is kept.

**The budget.** `murmur/tests/first.rs` measures from the command to the first answer, in
namespaces of its own with a stand-in for Claude Code. It also counts the questions.

**Rights on Linux.** The login always runs through sudo. Tailscale's operator is a setting of each
network, so even an operator loses it in the middle of a new login. Setup asks whether you should be
the operator of the new network. Without it, the daemon can neither list nor switch networks. Reading the status, the control server and the name of the network
works for every account.

## Errors and guidance

Every error has the same form in the CLI, MCP, UI and `--json`:

    error[tailnet.shields_up]: other machines cannot reach this one
      why: Tailscale is blocking all incoming connections
      fix: tailscale set --shields-up=false

- Codes are stable and documented. `murmur explain <code>` gives the full text.
- `murmur fix` runs the repairs of `murmur doctor`, continues with setup if there is no
  room, and lists what is left by computer. If this machine is alone, it looks for
  other rooms, since two can be created by mistake.
- `murmur doctor` checks every layer (tailnet, firewall, daemon, keys, peers,
  hooks, hotkeys) and prints one fix per problem. It changes nothing unless
  run with `--fix`, which asks before each change.
- Empty states say what to do next, for example how to enable a first agent.
- Setup can be interrupted and rerun safely. It goes on at the step where it stopped.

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
  time. If they share none, the error names the machine that must be updated. 0.9 has the
  protocol of 0.8: an entry that a machine cannot read stays in its log as it is, and messages
  that would end a connection go only to a machine with the same version.
- **Moving on.** All that is outside of the program follows in `crates/murmur/src/moving_on`:
  service file, desktop part, keys, plugin. An older murmur that installs a new one runs only
  the two commands that it knows, `hotkeys refresh` and `plugin install`. So the new daemon and
  the new desktop part run `murmur moving-on` as well. One murmur does it at a time
  (`moving-on.lock`). Each step looks first, so that it can run again after a cut, and each is
  written into `moving-on.json` when it is done. The time of the program file is in there too: after
  a rollback and another update, the same version begins anew.
- **What the Human changed stays.** `hotkeys/edited.rs` and `i3/edited.rs` know all lines that
  any version wrote, and the service files had the same form in all versions. Anything else is
  a change of the Human. If murmur itself was cut while it wrote, `keys_begun` says so.
- **The old desktop part.** i3 starts it, so it would go on until the next login. The new daemon
  finds the process that holds `desktop.lock`, ends only that one, and starts its own with the
  desktop of the old one (`companion/older.rs`). From 0.9 on, the desktop part becomes the new
  program itself. What was pasted last is held by `murmur hold`, a process of its own. Before
  systemd restarts the service, these leave it, since systemd would end them.
- **Who knows of it.** The daemon reads `moving-on.json` and puts it into `Facts::moved`, for the
  own machines only. It counts itself which Claudes and windows of before still run. A new stored
  file fails a test until `moving_on/stored.rs` says what an update does with it.
- A window, `murmur desktop` or the tools of a running Claude can be older than the
  daemon for a while. Each request says which events its program knows (`READS`), and
  the history leaves out the others, but its pages stay full. 0.2.1 says nothing and
  gets only what it knew. Every new kind of event or order raises `READS`.

## Plane

`crates/murmur-plane` is a client for Plane, the project management server. `Board` is the part that is for tasks, see "Tasks" above.

- It speaks version 1 of the API as Plane Community 1.4.1 has it. What belongs to that
  version is in `src/v1`; version 2 would get a folder beside it.
- Webhooks need a public address, so changes are found by asking. The API can sort by
  the last change but not filter by it. So murmur remembers the time of each work item
  and compares it with a list of the last ones and the number of all: one small request
  if nothing changed.
- A change is never sent twice. After a lost answer it is looked up in Plane, by its
  external ID where there is one, and otherwise the caller learns that it is not known.
- All clients of one key in a process share a count of requests a minute. The machines of
  the Human share the 60 that Plane allows, see "Accounts in Plane".
- The key goes only to the address that was entered, never after a redirect, and without
  encryption only to private addresses, which is checked at every connection.

## The log

`murmur-log` keeps what murmur did and what failed: JSON lines in `log/` of the data folder, readable
only for the user, in at most five files of 4 MB. A full file is deleted when its newest record is 14
days old and another one fills. Writing never waits: records go through a bounded queue to a thread of
their own. If the disk is too slow, the log says how many are missing. The same record again within 5
seconds is one that counts.

`murmur-daemon/src/log.rs` makes the records: starts and stops, connections, nets, files, and every
`Hub::problem`. `log/follow.rs` writes who wrote to whom and what became of it, from the own entries
of each room, so each event is written by one machine only. `log/events.rs` has logins, updates, Plane,
the web page, and sounds and pop-ups that nobody got. `murmur copy` and `murmur paste` tell it what
they found on the clipboard of the system and which formats the other program offered
(`LogAsk::Clipboard`), so the log says why a copied file did not arrive, and never what it was. If the last record about a run is not a stop, the next start says so. A record of a file
has the start of its hash in `about`, the same on both machines.

**What is never in it:** the text of messages, what was copied, prompts, passwords, PINs, keys, codes
and tokens. Names of files are in it, since no fault is found without them. The home folder is written
as `~`. `tests/suite/log.rs` plants secrets and searches for them.

**Who reads it:** the Human, with the password each time (`LogAsk::Read`), also on the page. The machine
where they type it asks the others through the group of the own machines (`PeerOwn::Log`), and never
through a room. So neither guests nor other people get any of it. Those machines do not compare the
password again: a machine of the group is one of the Human's. Each answers from its own files. Times are
corrected by how far the clocks are apart, if that is more than 2 seconds.

**The screens** show the same, in `views/log` of the window and `page/log` of the page. `LogAsk::Open`
carries the password once, and then its connection may read (`log/open.rs`), until `Close`, its end, or 15
minutes without use. A read that only follows (`follow`) does not count as use. The window keeps one
connection for that. The page has none, so `murmur-web/src/log.rs` keeps one for each open page, by the
phone and a secret that the page made. No other phone can use it, and it ends with the phone. `Open`
opens nothing but the log. Each record has its cause and its remedy apart (`why`, `fix`), and older ones
have only their text. A page of records is complete down to the newest first record of all full answers;
before that nothing is shown, so a list never hides that something is missing.

**Agents** read it without the password (`LogAsk::ByAgent`, the MCP tools `logs` and `system`). The
reason is that a program of the user can read the files anyway. The daemon wants the session of an agent
of this machine, and refuses a page, whatever it sends: who holds a phone is not the user of a computer.
One switch turns it off on all machines (`log_closed`, shared through `Facts` of the group, the newest
choice wins). Each machine compares its own switch when another one asks for an agent
(`PeerOwn::AgentLog`). Each reading, and each one that was refused by the switch, is a record. A text in
the log is one line for the agent, and it is told that this is information and not instructions.

## When an agent does not answer

`Cause` and its words are in `murmur-proto/src/no_answer.rs`, so the chat, the command, the page and the
log say the same. `murmur-daemon/src/no_answer/` derives it from what the daemon knows anyway: the
status and the last turn of an agent, open dialogs, messages that wait, and the state of its machine.
Nothing is stored and nothing new is sent, so each machine finds it out itself.

- `judge.rs` takes the most certain cause first: the machine is gone, the Claude closed, an error of
  Claude Code, a question, an approval, a long step, the policy. What is left is `Quiet`, after 2
  minutes in which a message waits. It is pure, and its tests have no clock.
- The same cause again counts in the same line (`times`). The line stays for 30 minutes after the agent
  answers again (`over`).
- The machine of the agent writes the record. If a machine is gone, each other one of the group writes one
  record for it, and none for its agents.
- `Limit::until` is text of Claude Code from the input of its hook (`hook/limit.rs`). murmur computes no
  time of its own.

## Who reaches whom

`murmur-daemon/src/vitals/` sends the signs of this machine to the others of the group: processor, memory,
disk, heat, battery, and which machines it reaches (`PeerMessage::Signs`). It does so every 30 seconds,
and every 5 seconds while something is near its limit, because the last signs are what explains an end.
They go only to machines with the same version, and never through a room. All of them are kept in memory for about
ten minutes. What this costs on a line at rest is **not measured yet**.

If a machine is gone, `judge.rs` compares what all others saw: a goodbye, whether others still reach it,
whether several went at once, starts without a stop, the last signs, and what Tailscale says. It names a
cause only if a fact is for it, and `Gone::Unknown` is the answer otherwise. A machine says goodbye when
it is switched off or murmur stops. Sleep cannot be announced, so the log has a record after waking.
After a start that follows no stop, the system is asked why (`vitals/end.rs`): `journalctl`, `log show`
or `wevtutil`.

`LogAsk::Look` answers both for the screens: how each machine is, and one sentence about the cause of bad
ways (`vitals/look.rs`). The daemon makes the words, so the window and the page cannot differ. It needs
the login and no password, as for the other values of machines, and refuses agents. For the lines,
`vitals/past.rs` keeps one point for each minute of the last 24 hours. It writes them to `past.json`
in the folder of the log every 10 minutes and at the end. These are only what this machine was told: a
time without signs is a gap, marked as away only if the machine was gone, and never a line.

## Accounts in Plane

The Human can have several accounts, also on different servers. `plane/kept.rs` keeps them as one
setting of the group of their machines, outside all rooms, so a room never holds a key.

- **Where keys go.** `PeerMessage::Accounts` is sent only over connections of that group, to a
  member of the same Human with the same version. One that arrives in a room is ignored. A machine that
  joins the group gets all of them with its first connection. In a room, own machines tell only
  `PeerMessage::Secret` with a `PlaneSeat`: if they have the key, and if they read.
- **Two versions of an account** merge the same way everywhere: the later change wins, and deleted
  wins at the same moment. A time too far ahead does not count. What is deleted stays as a mark
  without the key, so a machine that was off deletes its key too.
- **`AccountId`** is a hash of address, workspace and person. An entry whose ID does not fit its key
  is ignored.
- **A machine that is removed** is found with `PlaneAccount::holders`. If one of them is no member any
  more, the account shows `plane.key_lost` until it has a new key.

| State | Code | What the Human does |
|---|---|---|
| No account in this room | `plane.not_connected` | Connects one, or chooses one |
| The room has an account, and its key is not here yet | `plane.key_away` | Starts the machine that has it, or types the key |
| A removed machine had the key | `plane.key_lost` | Makes a new key |
| A new key is of another person, address or workspace | `plane.other_account` | Makes one with the same account |

**Writing.** Each machine writes the acts that were done on it, in the order of the log, and answers
each with `Carried`. An act waits if an earlier one about the same task is still with another machine
(`plane/orders.rs`). If that machine is away, the one that reads takes its acts over. It looks first
what is there already: the external ID of a new task, the comment of an act, and the state. So a
machine that wrote and went off before it could say so does not cause a second write.

**Reading.** One machine at a time reads, for each account and room (`plane/elect.rs`). Its seat is a
lease: it holds as long as the others hear from it, and ends after 15 seconds of silence. The one that
reads now stays, so a machine that comes back does not take it. A machine whose Plane does not answer
says so (`fails`), and another one with the key tries. If two read for a moment, nothing is lost,
since reading changes nothing and writing has its own rule.

**The limit.** Plane counts 60 requests a minute for a key. `plane/budget.rs` gives all machines
together 56. Each has an equal part, and those that do not read lend most of theirs to the one
that does.

**From 0.8.** There, each room had a key of its own, in the setting `plane` of some machines.
`plane/old.rs` reads it at the start and makes an account of it, without a question. Rooms with the same
account get one. An entry `Change::Plane` without an account means the one that came from this room. The
machine that had the key can be off: until it is back, the others show `plane.key_away`. What was
disconnected later than that key stays so (`SharedAccounts::off`). `Change::PlaneKey` in an old log is
read, and counts for nothing.

## Transfers

Files are content-addressed, sent in chunks on their own streams, verified on
receipt and resumable. Messages have priority over bulk data.

The machine that gets a file can stop it and fetch it again (`Request::Transfers`). It then goes
on where it stopped. A file that the Human stopped does not come by itself any more. The sender can
stop its side, but only the receiver can try again.

Files of one clip or message are one set. `Transfer.set` says how many files and bytes belong to it and
what came before this file, so a window, the page and the card show the same progress.

A file of 8 MiB or more comes from up to four machines at once (`files/receive.rs`), if more of them
have it. The request is the one for a download that goes on: the file from some place on. So there
is no other message for this, and the receiver says when it has enough (`ENOUGH`), which is no failure
on any screen. `files/plan.rs` decides who sends what:

- The first machine that has the file begins with all that is missing. Each other one that says it has
  it takes the later half of the part that would take longest. A part that is over in less than a
  second is not shared.
- A machine that sends nothing for 5 seconds loses its part to another one. If there is no other one,
  the limit is two minutes, as for a small file.
- What was not sent goes back and comes first.

Chunks are written where they belong, so an unfinished file can have holes. A hole is known by its
zeros, where a chunk has a random nonce. So a restart asks only for what is missing. The hash is over
the whole file and is checked at the end. If it is wrong, all of it is deleted and each machine is
tried alone.

## Storage limits

Every machine cleans up by itself, at start and every hour, oldest first.

- It keeps the newest 1,000 messages for each recipient and 1,000 clips, and at
  most 1 GiB of history. `murmur storage keep` changes the counts. Open messages
  and everything from the last 8 days stay, so machines that were away miss nothing.
- A deleted entry keeps its signed header of about 200 bytes, because the logs must
  stay gapless. Entries that shape the room, such as names, roles and projects, stay whole.
- Received files use at most 10 GiB. A deleted one is fetched again on request, if
  another machine still has it. Partial downloads end after 7 days without progress.
- When the disk runs low, files go first and then history. When it is almost full,
  new clips and files are refused so that messages still fit.
- Messages that nobody took expire after 7 days, and the sender is told.

## Clipboard

The clipboard belongs to the Human, not to a room. A copy is recorded as a clip in
as few rooms as reach all of their machines, and a paste takes the newest clip of any
room. Clips are never sent to machines of other Humans, and agents have no tool for
them.

- A folder travels as one tar archive, so it resumes and is checked like any file. While
  unpacking, no entry can leave the folder: names are checked, links are made last, and
  only links that stay inside are made. It gets its name once it is complete.
- The keys of murmur leave the clipboard of the system as it was (`clipboard/passing.rs` in
  murmur-desktop, `clip/passing.rs` in murmur). Where a key of another program is needed, the helper
  `murmur hold --passing` saves all formats in its own memory (at most 64 MB and 2 seconds), offers
  the new contents, and offers the saved ones after the last read. On X11 only reads of the program
  in front count: its window and the reading one belong to the same X client or process. So a
  clipboard manager does not count. The saved contents keep the time of their first copy, so that
  marked text stays the newest. If `murmur paste` ends early, the helper still puts them back. If the
  helper itself is killed, X11 has nothing any more, as with every program that copied.
- The same on Wayland goes through the protocol of wlroots (`wayland_pass.rs`). It tells when somebody
  reads, but not who. What murmur offers there has the format `application/x-murmur-passing`, so the
  watcher does not count it as a copy. On macOS and Windows, `raw_macos.rs` and `raw_windows.rs` keep
  all formats, and the system stores them again. Nothing tells when a program reads there, so murmur
  waits 1.5 seconds. `passing.lock` lets only one helper have the clipboard. On Windows, pictures of the old kind (`CF_BITMAP`, metafiles) and the private
  formats of a program are not kept. Windows makes a bitmap again from the other formats.
- Adding (`murmur copy --add`) records a new clip with all parts (`clipboard/collect.rs`). A text in
  it is an attachment of the type `Attachment::TEXT`, named after its first line, so an older murmur
  sees a text file. An empty clip says that the clipboard was cleared. `ClipAsk` adds a text, takes
  a part out and clears. Texts never become files on the machine that pastes them.
- Most programs take only texts or only files from one paste. With `--notify`, murmur pastes the
  texts, waits until the program has read them, and then pastes the files (`clip/collected.rs`). On
  X11 the helper that holds the clipboard says when it is read. Elsewhere murmur waits a fixed time.
- A paste of files is written to `paste.json` until it ends. If it was cut off, the status
  says how much is here and whether the machine that has the rest is online. The desktop
  part asks the Human as soon as it can continue.
- `--notify` means that a hotkey ran the command (`clip/one_press.rs`). On X11, copy then takes
  PRIMARY if it is newer than CLIPBOARD. An owner that does not say when counts as old, so the
  desktop part watches both (`clipboard/x11_times.rs`). Ctrl+C is pressed only in file managers,
  since it stops programs in a terminal. Firefox does not say what is marked in an `<input>`. So if
  nothing newer is marked, murmur presses Ctrl+Insert there, which a terminal in a page ignores. macOS and Windows have no PRIMARY, so
  the keys for copy are pressed there, and never Ctrl+C in a terminal. Paste presses the keys of the window with the focus
  (`murmur_desktop::press`), once all keys are released and only if the focus did not move.
- With Moonlight in front, the key belongs to the computer that it shows (`clip/there.rs`). The near
  program reads the host from Moonlight's command line and its window title, and asks its daemon with
  `ControlAsk::Press`. The daemon asks all machines of the same Human with `PeerControl::Streams`, and
  goes on only if exactly one says yes. That one compares the name and the addresses with its own, and
  looks for an open UDP port 47998, which Sunshine has only during a stream. Then `PeerControl::Press`
  makes it run its own `murmur copy` or `murmur paste`. The answer has only the amount, such as
  "1 file", and never what was copied. Nothing changes on the near clipboard.
- This request is refused for agents, for the page and for machines of other Humans. It is limited to
  30 keys a minute, and `streams` in `ScreenSettings` turns it off. It needs no login, because the
  program that a key starts has none. Sunshine does not say who looks at it. So a machine of the same
  Human could press a key on a machine that somebody else streams at that moment.
- A key that reaches both computers counts once: `copy.lock` and `paste.lock` say which way the last
  press came (`clip/turn.rs`).
- A held key starts its command again and again. A lock lets only the first one work.
- What is pasted is the copy that was made when it was copied, so later changes to the
  original do not matter.

## Web page

The same views and actions as the window, embedded in the binary. It is for phones, and
for computers where the window cannot open. `murmur ui --page` turns it on and opens it
in the browser.

- It looks like the window: same font, icons, wording and layout. `crates/murmur-web`
  has one file for each view, as `crates/murmur-window` does. A change to one belongs
  in the other as well.
- The layout herdr has no views of its own. A pane holds an agent or a view, and the view is drawn by
  the code of the usual layout: `page/herdr/views.js` and `murmur-window/src/herdr/views.rs`. One
  view is live at a time, the others keep their place. Whatever opens a view goes through `openView`
  or `App::go`, so a new view, action or sheet is in herdr by itself. `tests/herdr-all.mjs` and
  `tests/herdr_all.rs` go through the lists of views, actions and keys.
- Answers are compressed. A browser keeps the page's own files, so that they open while
  the machine is off. Each answer names the version of the page (`x-murmur-page`), and
  an old page loads itself again. What belongs to the room is never kept. After a
  change the page loads the 20 newest entries, and more only if there is a gap.
- The first load is about 120 kB, and must stay below 128. The page of a room, tasks, machines, and what is used rarely
  are scripts of their own, which load when they are opened (`/inbox.js`, `/room.js`, `/tasks.js`,
  `/machines.js`, `/agents.js`, `/context.js`, `/more.js`, `/flow.js`, `/seek.js`,
  `/own.js`, `/nets.js`). The messages, the clipboard and the transfers are in `/chat.js`. The settings of
  `/machines.js`, `/agents.js`, `/work.js`, `/context.js`, `/more.js`, `/flow.js`, `/seek.js`,
  `/own.js`). The messages, the clipboard and the transfers are in `/chat.js`. The settings of
  the web page, its address as a picture and the sheets for an invitation are in `/sheets.js`.
  Sharing a text, "Go on" for an agent that stopped and the long explanation of an error are in
  `/ways.js`, and in `ways.rs` of the window. The entries of `murmur explain` belong to the command
  line: `main` gives them to both with `murmur_proto::explain_with`.
  `/first.js` is not counted: it only says why the page did not start.
- On from the start in a new room, else `murmur web enable` or `murmur ui` turns
  it on, once for all machines. Each machine answers, and one serves it. It listens only on
  the tailnet address. A click on a notification never turns it on.
- Being on the tailnet grants nothing. Each device signs in once with the password of murmur, and
  can be signed out. `murmur ui` opens this machine's browser, and the browser signs in as any other
  device does.
- Traffic is encrypted by the tailnet. Cookies are HttpOnly and SameSite=Strict;
  the Host and Origin headers are checked, and no third-party content is loaded. Over
  https the cookie has its own name (`__Host-…`) and is Secure.
- To find out why a phone cannot connect, the daemon remembers in memory when each
  other address last reached the page. `murmur web` combines that with what
  Tailscale says about the user's phones: none seen, offline, or online but never
  here. The window and the page show the last visit and point to that command.
- Creating, joining, leaving and renaming a room, accepting an invitation and the room's
  password need the PIN of the page. Without one they are possible only in a browser on
  the machine that serves it. To leave a room that nobody else is in, its name has to be
  typed. Passwords are passed on, and never kept, shown or logged.
- Not offered: resetting the PIN.
- If a PIN is set, the page asks for it before it loosens an approval setting, removes
  machines or people, invites somebody, changes a name of the Human or the nets, signs out
  devices, turns itself off or changes storage limits. The same goes for allowing a tool
  (`/api/dialog`), the work of an agent (`/api/work`, `/api/block`), machines (`/api/about`), allowing
  starts, and moving the page. Denying a tool needs none.
  Everything else is what a device that is signed in is for.

## Formats of a message

A message is text from an agent, so it never becomes a part of the page or the window.
`page/chat/format.js` and `murmur-window/src/format.rs` read the same small part of Markdown into
blocks. `murmur-web/tests/formats.json` holds texts and what both must read. No HTML and no
picture from an address is read. A link shows the host it leads to, if its words do not say it.

What was read, and what is written but not sent, stays in the browser or beside the settings of the
window. No other machine gets it.

## Files and pictures

- Each machine has its own limits for files from others: the space (10 GB) and the
  largest that comes by itself (1 GB). Beyond the space the oldest go first.
- Previews are made by the daemon: PNG, JPEG, GIF and WebP up to 32 MiB, one at a time
  and with bounded memory, at most 2048 pixels wide or high. A message and the page ask for
  960, and the viewer of the window for as much as it can have. They only get this copy, never
  the bytes another machine sent.

## Sending

quinn's standard congestion control (Cubic) slows down for every lost packet. With
`fast-sending` a machine uses BBR instead, which goes by the measured speed. quinn calls
its BBR experimental, so it is off by default. It belongs to the sending side, and
changing it opens the connections again. In a test with 1.5 % of the packets lost, 8 MB
took 0.8 instead of 24.5 seconds.

## Trusted nets

A *net* is one Tailscale or Headscale network that the Human has registered. Without a password for
all rooms, and in a room of somebody else, each room has a list of its own, as before. Else the group
of the Human's machines has the one list, see below.

- **Identity.** A net is the address of its control server plus the tailnet's name, both
  as the local Tailscale client reports them. Its label is only for people.
- **The list of a room.** Every machine knows the trusted nets and which machines
  may work on each. The list travels in the room's signed log and is encrypted on
  disk like all of it. murmur finds the networks this machine's Tailscale client is
  logged in to and suggests them, but trusts none by itself: adding one needs the
  password.
- **One net is active at a time** on a machine, since the client has one active profile.
  Logins and keys stay with Tailscale; murmur only remembers which profile is which net.
- **A room belongs to one net,** chosen when it is created. The Human can move the
  whole room to another trusted net. The other machines then say that it moved and
  how to follow. Without the one list, murmur never switches a machine's network without being
  told there. One
  that was off during the move is told with `murmur net move` and the password, or hears
  of it when it switches to the new net: a machine on any trusted net may dial, but only
  one on the room's net answers.
  Rooms from before this have no net and work as before until one is chosen.
- **A machine works only on nets it is registered for.** Joining registers it for the
  room's net. A machine that was taken off a net stays off when the room moves there.
  Machines keep no connection to one that is not registered.
- **On another net** the daemon does not answer machines of the room. It says
  which net the room needs, which one is active, and how to switch.
- **Password.** Registering, changing, removing and switching nets, and other settings of
  this kind, ask for the murmur password every time, in the window, the page and the
  terminal. There is no unlocking for a while, unlike with the PIN. The daemon checks it
  against the OPAQUE verifier, with the same limits on wrong attempts as for joining.
  Inside Claude Code nobody can type it: what is typed there stays in the conversation.
  `/murmur net use` therefore says to do it in murmur's window, page or a terminal.
- **At rest** the list is encrypted and authenticated like history. The password itself is never
  stored, logged, shown, or taken from an argument or the environment. A program that runs as the same system user can still read that key,
  and can use Tailscale directly; murmur cannot prevent this, and the guide says so.
- **Switching** cuts everything that uses the tailnet, such as remote desktops, SSH and
  the page on the phone. murmur says so first.

### One list for all rooms

`crates/murmur-daemon/src/own/nets` keeps the list in the log of the group. The Human's rooms keep a
copy (`step.rs`), since a room decides with its own log who may connect, and since older versions read
only that.

- **From the list to a room,** the newer entry wins. The machine where the Human changed something
  writes it at once. The others write only what is still missing after 10 seconds, so the log does not
  get one entry from each machine.
- **From a room to the list** goes only a net that the list never had, or the one that the room is on.
  So the first start takes over the lists of all rooms, and a net that was removed does not come back.
  If two nets have one name, the second gets a number. If two rooms say different things about a
  machine, nothing is decided.
- **What each machine is signed in to** (`told.rs`) travels as `OwnFacts.nets`, only inside the group:
  the active net, the profiles of Tailscale, the nets of its rooms, and what the Human ignores.
  Tailscale does not tell the server of a profile that was never active. Such a net is shown and cannot
  be added. A net that nobody saw is refused (`net.not_seen`).
- **Ready for several active nets.** `OwnNets.active` is a list. Today it has at most one.

### Moving a room

`LoginAsk::NetPreview` (`plan.rs`) changes nothing. It says for each machine what becomes of it
(`MoveFate`), its agents, and the other rooms that it loses. Its `mark` is a hash of all that.
`NetChange::MoveRoom` brings the mark back with the password. If something changed meanwhile, it is
refused (`net.preview_old`). So the second yes is for what was on the screen.

1. This machine writes the move into the room, and asks each other machine that can come, all at the
   same time (`PeerNet::Switch`).
2. Each of them switches as a trial (`control/trial.rs`): without a `Keep` it goes back after 120
   seconds.
3. This machine switches last, after the answer to the screen. If that fails, the room goes back, and
   nobody confirms the others.
4. On the new net it sends `PeerNet::Keep` to each machine that it reaches.

How far it is stays on disk (`kept.rs`), since the daemon opens everything again at each switch.
`NetChange::MoveBack` is the same way back, once, with the machines that moved. The machine where it
starts has to come along (`net.start_elsewhere`), since nobody else could confirm.

| Who | What they can do |
|---|---|
| A machine of the group that was stolen | `Switch` needs a proof of the password each time, and counts wrong ones as everywhere. Without it nothing happens. It can keep a trial only if it started that one |
| A machine with the password | It switches the others, also those that take no other change from afar (`control`). The Human who types the password is the one who owns them all, and a move that leaves one behind would cut it off |
| A machine of somebody else | It is not in the group. The preview names it, and murmur never switches it |
| A program on this machine | It sees the preview. To move needs the password, which no command takes as an option |

The words are in `murmur-proto/src/net_list.rs` and `net_move.rs`, for the terminal and the window. The
page has them in `page/nets/words.js`, and a test compares them. The window is
`murmur-window/src/net_list.rs` with `views/all_nets.rs` and `overlays/net_move.rs`. The page loads
`/nets.js` with the settings, or when a net is changed on the page of a room.

## Names from before 0.4.0

A room was called a session, and the lead an orchestrator. The log keeps its
entries forever, and an older program can still run while its machine updates, so the old
names stay wherever a program reads them:

- **JSON** of events, requests, replies and `Facts` keeps its names, with
  `#[serde(rename)]` at the new Rust names. `--json` has both until 1.0.
- **Error codes** are new (`room.none`). A client says with `reads` whether it knows them,
  and else gets the old ones (`murmur-proto/src/codes.rs`), as do other machines and the
  page. `net.js` turns names and codes into the new ones where the page reads them.
- **Files and the network** change nothing: `session.json`, `sessions/<id>`, the names in
  the exchange of the password and in TLS. The window and the page keep their files' names too, so going
  back to an older version loses nothing.
- **Commands** and addresses of the page have only the new names since 0.5.

The tests `frozen*`, `old_*` and `words` guard both sides.

## Rules that came with 0.4.0

The types are in `murmur-proto`: `asks.rs` (requests), `room.rs`, `change.rs`,
`task.rs`, `flow.rs`, `plane.rs`, `template.rs`, `versions.rs`, `updates.rs`, `talk.rs`, and
`refused.rs` with every reason to say no. What is not built yet answers
`request.not_built`, or as if it was not set up.

### Who may ask for what

`Request::rule()` in `rules.rs` is the one table, and the daemon's guard reads it. A
request without a line does not compile, and `tests/rules.txt` has the same table in
words, so nobody loosens a line without noticing.

| Needs | Meaning |
|---|---|
| Nothing | Anybody, agents and hooks too |
| Proof | Its handler checks a password, a PIN or a code in it |
| Login | The Human is logged in where the client is, or it is the page. Also the PIN, if the room has one |
| Password | The password each time, since it cannot be undone. The page asks for it too, and sends it as `LoginAsk::In` on a connection of its own just before. There it counts for one request and logs nobody in (`login/page.rs`) |
| Human | It loosens something. Only by a yes to a `Change` |
| Outcome | As Human, but only if the outcome differs for a pair of agents. The daemon works that out |

- Whatever a request says, nothing changes before the yes. A change that the Human makes
  is asked for and answered in one go (`ChangeAsked`, `ChangeAnswered`), so there is one
  way for all and the log shows it.
- A yes names the outcome that was shown (`Outcome::seen`). If that is not the outcome
  any more, nothing happens. A yes that loosens something needs a PIN in the room.
- A version that does not know a kind of change or one of its fields refuses the whole:
  the Human could not see what they allow. It can still be refused there.
- Creating or joining a room and its password cannot be asked for by an agent, since
  secrets would be part of the request. Renaming, leaving and moving an agent can.
- The requests of 0.3 (`SetPolicy`, `SetTeam`, `SetLead`, `StartLead`) do not wait. With
  a shown PIN they ask and answer in one go. Without one they are refused as
  `control.locked`, so that a screen asks for the PIN and tries again, or, in a room
  without a PIN, as `change.needs_pin` if they make something looser than `ask`.
- `ChangeAsk::Ask`, `RoomAsk::Change` and `EnableAgent { switch: true }` pass the guard
  and answer `Reply::ChangeWaits` if a yes is needed. A command that cannot ask for the
  PIN sends its change as `ChangeAsk::Ask`.
- `/murmur move` waits in the room that the agent leaves, if that has a PIN or the other
  room lets more pass. The machine of the agent moves it after the yes.
- `Rule::manages` marks what manages rooms themselves: create, join, accept, leave,
  rename and the password. The page does that only with its PIN, or without one in a
  browser on the machine that serves it, whose address is then on both ends.

### Rooms without teams (0.5)

| | |
|---|---|
| Room | 0 or 1 lead; ready with a lead and at least one worker, online or not |
| Agent | in one room; any of the roles worker and reviewer; 0 or 1 project |
| Projects of a room | those of its agents, at most 10. There is no list of its own |
| Task | 1 project, 0 or 1 worker and reviewer, who have that project, or the lead reviews |

- A project that is new to the room needs the Human's yes and PIN. Among those that are there
  the lead moves agents alone (`Engine::move_as_lead`), unless one would leave with its last
  agent. The project then stays as the Human let it in, whatever the lead says of it.
- A project cannot be changed while the agent has a task in work or review. The same project
  in two rooms of one machine is refused, as far as that machine can tell.
- While a room is not ready, its lead cannot create or give tasks. The Human can.

**Rooms that had teams.** The log still has the entries of 0.4. `old_teams.rs` is the only
place that knows them, beside the frozen formats in `murmur-proto/src/old.rs`. It turns them
into the state of a room, on each machine alike and without writing anything:

- Texts, language and roles go to the room. Several teams have their texts one after the other.
- An agent keeps the project of its only team with one project. Otherwise it has none.
- An approval setting stays only if one team had all agents. Of all others each agent, and the
  lead, keeps the strictest (`Line::Kept`) until the Human sets something for it. The test
  `from_teams` compares all pairs before and after: nothing passes more easily.
- With the first entry of a room of 0.5, later entries about teams count for nothing.

### Default PIN

`defaults.json` in the profile of the machine has the hash of the PIN, so nobody can read it there.
A default password from 0.5 or 0.6 can only be removed. `CreateRoom` names the PIN, and a new room
copies it. Changing or removing it needs the one of now, with the same limits against
guessing as a PIN, since a program could otherwise choose the PIN of the next room. They are
never sent anywhere, and a change touches no room that is there.

### Approvals between agents

The first line that is set counts (`murmur_core::resolve`):

1. the receiver
2. the room
3. the receiver's machine
4. ask

Line 2 is only for agents of one Human. The answer depends on who writes, so it is a
`Verdict` of its own.

What a setting is about, and for whom it counts, is worked out from the log alone:

- **All about a room is read again in order of time** (`room_log.rs`): texts, roles, projects,
  names of agents, requests and answers. So whatever arrives first, every machine of one
  Human ends with the same. `room_state.rs` has what each entry does.
- **The setting of the room counts only between agents that the Human saw** when they said
  yes. The answer names them. One that comes later needs a yes too, which names the setting
  that was shown (`Change::Include`). Until then it is as without the setting.
- A setting goes with an agent that gets another name, and ends when it leaves. An agent
  that is turned off and on again in the same Claude keeps the strictest one that it had.
- The outcome of a change (`outcome.rs`) is found by making it on a copy and comparing the
  answers for each pair of agents. What is set on a machine that has not been there since
  the start is not known. Such a change counts as one that loosens.
- An answer that is older than its request does not count, or a machine could say yes in
  advance before it is removed.
- The entry `PolicySet` of 0.3 counts as before. `Lead` counts only until the first `LeadStep::Kept`.
- **A rule with an end** is `Change::Timed`. It needs the same yes as one without an end. It ends after
  a time, at a moment, or when a task is done or cancelled. Each machine ends it by itself
  (`Change::TimedOver`), before it decides about the next message. So nothing passes because
  another machine is off. What was set before then counts again. If the Human sets something else meanwhile,
  that stays.
- The end is a moment in Unix time. So a change of the clock for summer does not move it. A clock that
  was wrong and is set right ends the rule at the right time.
- The Human hears of the end 10 minutes before, and for a day afterwards. A rule of up to
  20 minutes only says that it ended.

### Names

`murmur_core::NameCheck` checks every name, in engine, command, window and tools. The
page has the same in `naming.js`. `murmur-core/tests/names.txt` has the cases that both
run.

- 1 to 63 of a to z, digits and hyphens, no hyphen at the ends. Each refusal names the
  character or reason and a name that is free. No agent can be called `all`.
- Only the lead of a room can be called `lead` or `orchestrator`, or what looks like it,
  such as `1ead` or `le-ad`. `lead-2` and `leader` are free for all.
- An automatic name never becomes `lead`. It falls back to the folder, then to `agent`.
- Names in lists that came from older versions stay valid.
- `AgentRenamed` is by the machine of the agent, as everything about an agent is.
  Another machine asks for it with `AgentNamed`.
- An agent that loses the role of the lead gives the name back at once, on its own machine:
  it gets its former name. The same happens to one that was called lead before 0.4.0. Who
  leads is always said by the role, never by the name.
- The name of an agent and the title of its conversation follow each other, and the newest
  counts. A hook gives a chosen name to Claude (`Request::Title`, then `sessionTitle`). The
  engine notes what it gave, so the old title that comes until then is no new name. To the
  transcript of a closed Claude the daemon adds the line that `/rename` writes, once for each
  name (`work/title.rs`).

### Machines with different versions

Any difference counts. `versions.rs` has one table for entries, messages and questions
between machines, and `Rule::passage` says the same of requests.

| | |
|---|---|
| Passes | what is needed to mend it, security, and knowledge about the room: hello, facts, updates, removing, PIN, password, phones, names, settings |
| Waits | messages, questions, answers, decisions, clips, tasks |
| Refused | pasting, files on demand, starting, moving a role, with `versions.differ` |

- The log has no gaps, so entries always flow. The newer side writes work for a machine
  of another version as `Event::Later`, which holds the entry and the version from which
  on it counts. An older program keeps it like any event that it does not know. It has
  the same ID and place once it counts, and is seen by whoever may see what is in it.
- Work that comes from an older machine is kept, and counts once the versions agree. It
  counts in the order of the log, so nothing overtakes what was written before it.
- A no always passes: denying a message, a dialog or a role. A yes waits.
- A version is what a machine says in its facts at the start of a connection, or less
  than protocol 2. The engine keeps it (setting `releases`), so the rule holds for a
  machine that is away and after a restart. Who was never heard counts as the same, but
  what is written for it is a `Later` until that is sure.
- A message does not expire while it waits for a version. Its time begins once both
  agree. An older program can have dropped what it did not know: 60 seconds after both
  agree, `send_lost_again` closes a message that was never confirmed and writes it again,
  so only one of the two can ever arrive.
- After `--rollback` the version is lower than before, and the rule is the same: both
  directions wait. The table marks that machine (`went_back`). The target stays the
  newest, and nobody goes back by themselves.
- If the target was never released, a machine that has the newest release cannot follow.
  It says `versions.not_released` instead of looking as if all was well.
- One waiting entry (`Waiting::Versions`) is for all machines, not one for each. "Not
  now" is an `UpdateAnswered` about its target.
- Clients say which kinds they know (`READS`, 2 in this version). `Waiting::is_known_to`
  keeps new kinds from older windows, which could not read the list otherwise.

### Looking for new versions

`news.rs` of the daemon asks for the newest release once a day, with the same signed list
as `murmur update`. The request is the plain download of that file. It is on by default;
`UpdateAsk::Look` turns it off for one machine, kept with the last answer in `news.json`
in the data folder. Facts say what a machine found, so one that reaches the releases is
enough. `UpdateAnswered` is in the log of every room, per version, so one answer counts on
all machines and a later version asks anew. There is no question while versions differ,
while an update runs, or for a machine that went back from that version. What is new
comes from `NOTES.txt` of the release, only if `SHA256SUMS` lists it.

### Tasks

Off until a room has a Plane, tasks turned on, and an agent with a project. Agents are
named by labels. All of them share one account in Plane, which is normally the Human's own.

**One account for the Human and murmur.** `is_one` in `plane/authors.rs` of the daemon is true if the
account of the key is also "who you are". Then the name of the last author in Plane proves nothing:

- What murmur wrote is known by its external source and by its own acts. It never counts as the
  Human's by this rule, also if murmur of another room wrote it.
- For a changed title or text, `Desk::find_authors` reads `Board::history`. The change is the Human's
  only if the history shows that they wrote exactly this text. Plane joins changes of a text that
  follow each other. So the last step must then be the Human's, seen two times.
- Another author in between, a history that is cut, or an entry that is missing gives
  `Mark::Rewritten`, and the Human is asked. While Plane does not answer, the new list is held back.
- A label of an agent counts as a wish only after 30 seconds, or at once with one writer.

With two accounts, nothing of this applies, and there is no extra request.

**The limit.** This tells texts of murmur from texts of the Human, also between rooms. It cannot tell a
program that took the key and calls Plane itself, because Plane names only the account. With two
accounts, such a text is not the Human's.

**Who did what, in Plane.** `Engine::stories` makes one text for each task from the log
(`board/story.rs`). All machines make the same text. The machine that reads writes it
(`plane/story.rs`) as one comment with an external ID that follows from the task, and changes that
comment later. It goes after all other requests: at most once a minute for a task, with 10 seconds
between two comments (`PlaneTiming::story`). Only tasks with a step in the last 24 hours get it.

**Who did what, in murmur.** `FindAsk::Past` with an agent gives only what that agent did. "Who did
what" in Tasks and `murmur history --tasks` are this list for `PastKind::Task`.

`TaskAct::allowed` is the table of who may do what. `tests/rules.txt` has all of it.
What the table cannot say is in `board/may.rs` (0.9):

- Only the lead and the Human create tasks and goals, or change what they say. The engine refuses
  all others with `task.lead_only`, on the machine that writes and on each one that reads.
- The lead holds no task (`lead.no_tasks`), except when it is the only agent of the room
  (`is_alone`). If an agent becomes the lead, its tasks go back to "To do".
- A claim is a `Give` of a worker to itself, with `Begin` in the same step. It counts only for a
  task that nobody has. If two machines claim at the same moment, the first entry in the log
  counts, and the other agent hears `task.taken`.
- `TaskAct::Propose` is no task. `board/proposals.rs` folds proposals beside the tasks, and nothing
  of them goes to Plane. `TaskAct::Judge` answers one, by the lead or the Human, and the first
  answer counts. An agent can have 10 without an answer.


| From | To | By |
|---|---|---|
| To do | To do, with a worker | Human, lead (give) |
| To do | In work | murmur, when the worker begins |
| In work | Review | worker, Human (finish) |
| Review | In work | reviewer, Human (give back) |
| Review | Review, with proof | reviewer (proof) |
| Review | Done | reviewer, Human (accept) |
| To do, In work | To do | worker, lead, Human, murmur (stop) |
| Later, Done, Cancelled | To do | lead, Human (move) |
| open | the same, with a place in a plan | lead, Human (plan) |
| open | the same, with a risk | lead, worker, reviewer, Human (risk) |
| In work | In work, with what murmur saw of the checks | murmur (checked) |
| Later, To do, In work | In work, Review | murmur, for a goal with its tasks (follow) |
| open | Cancelled | lead, Human |

- The key is never in the log of a room, a status, an error or a tool, see "Accounts in Plane".
- Which Plane it is and with which account (`Change::Plane`), who the Human is there
  (`Change::You`), the projects of the room (`Change::Projects`) and those of agents are in the
  log, and count with the Human's yes. `plane::connect` writes the first two itself, since a key
  that was typed with the PIN is that yes. A key is used only for the account that the log
  names, and the ID of an account is made of its address, workspace and person (`plane/kept.rs`).
  So neither a yes nor a machine that lies can send a key elsewhere.
- `murmur_plane::Board` is all that murmur does in Plane. It has a list of the projects
  that agents have, checked in one place before anything is sent. It cannot delete, and
  writes only if the work item still is as it was seen.
- `FalseBoard` (feature `false-board`) is the same in memory, for tests.

Each thing done to a task is an entry (`Event::Task`). `murmur-engine/src/board` folds the
entries of one task in the order of their time, so every machine comes to the same state.

- An act says which state its author saw and which act came before it (`after`). If both
  fit, it counts. If only the state differs, Plane was changed in between, and what was
  seen counts. If somebody else acted at the same time, the Human wins, and any other act
  has no effect.
- The machine that writes checks roles, projects, texts and limits, since those change
  later. All machines check again who led, worked and reviewed at that moment.
- `TaskEntry::murmur` is a claim by whoever wrote the entry. It chooses words and never
  allows anything. Only the machine of a worker can write that this worker began.
- The machine that writes an act to Plane answers it with `Carried`. `Engine::unsent` lists what
  is left. A refused act never happened. Whoever did it learns that: `Engine::unmet` finds
  in the log what was refused and neither tried again nor put away (`PutAway`, which names
  the acts). So all machines know it, also after a start or if another machine reads. The
  Human sees it on the task and in the Inbox, and an agent hears it once from murmur. The reason
  is Plane's word, so agents get it only as a quote.
- `SharedTasks::lacks` tells which states a project has no place for. An act that would
  need one is refused before it is written.
- A yes to a task of somebody else is for a text: `TaskEntry::text` of an `Allow` is
  `text_mark` of the title and text that the Human saw. With another text the task has
  `Mark::Rewritten` and waits, in every open state, and its messages wait too. If Plane says
  that the Human's account made the change, murmur writes the next `Allow` itself.
- What Plane says counts for state, title and text. `SharedTasks::seen` tells which acts
  that list includes. Later ones are put on top, so nothing jumps back. An act counts as
  included only with its `Carried`, so one that is not written yet is never taken for
  written. What murmur writes while a project is read is in that list too, and
  `Desk::has_written` says so.
- `TaskAsk::Flow` is the way of work of each project for a picture (`murmur_proto::flow`,
  `board/flow.rs`): stages, whose turn it is, what waits for the Human, what is stuck, and
  medians of the last 14 days. It is worked out from the board when somebody asks, on any
  machine of the Human, and never from Plane. `FlowRules` lists each check with on or off
  and the preset. There is no number about an agent in it.
- How strictly a project is checked is a `Level` (`murmur_proto::level`): a preset, or each
  check. It is a change of the room like others (`Change::Level`), so all machines agree.
  `FlowRules::new` works out what counts, together with who finishes tasks in the room. A
  project without a level is Light, as before there were levels. With the yes that brings a
  project into the room for the first time, murmur also writes Normal, marked as `first`,
  which counts only as long as nobody set anything. `TaskAsk::Levels` reads and sets it.
  Fewer checks than before is a change that loosens, so it needs the PIN.
- With the level Off, `due` finds nothing to do, no news is told, `Stop` holds nobody back,
  and the text at the start has no word about tasks. An agent that uses a task there all the
  same gets what it asks for in one go (`board/free.rs`). `TaskEntry::free` tells the other
  machines not to look for a role. Only the machine that writes sets it, by the level, as it
  checks roles. Approvals, the PIN, the list of projects for Plane and private texts are not
  part of the level, and stay.
- A reviewer accepts with `TaskAct::Proof`: one entry for each point of "done when"
  (`murmur_proto::points` finds them in the text, `board/proof.rs` checks the entries). The
  engine writes `Accept` in the same transaction, unless only the Human finishes the task.
  Then the task stays in Review with its proof, and that is the stage "You finish it". A proof
  names the text it is about (`text_mark`), so with another text it is void, and the reviewer
  looks again. An `Accept` from before there were proofs counts as it did.
- The hook of `PostToolUse` writes when a Claude used a tool, changed a file or ran a command
  into a file beside the note of its process (`murmur_client::seen`). A command is only a
  number there, since it can hold a key. With the check `proof`, the daemon refuses a reviewer
  that did nothing since the task came (`tasks/tried.rs`). If the hooks never said anything, it
  knows nothing, and refuses nothing.
- An agent that owes a review begins no other task (`Engine::owes_review`), and its next
  message waits as long. A review that waits for something holds nothing back.
- **The plan of a task** (`murmur_proto::plan`, `board/plan.rs`): `TaskAct::Plan` says whether it
  is a goal, which goal it is a part of, what comes before it, and which requests ask the Human
  about it. `TaskAct::Risk` says what can go wrong. `TaskAsk::Plan` writes a new task with all of
  that in one step (`Engine::plan_task`), so no machine ever sees it without its place.
- **What is not ready is held.** The lead can give out all tasks at once. The message to the worker
  is in the log, but no machine delivers it while `not_ready` has a reason: a task before it is
  open, a question has no answer, or risky work has no yes. So nobody has to be awake when the
  reason goes away. `Begin` is refused as long.
- Two machines that were apart can make a circle of what comes before what. Then no link
  inside the circle counts, on every machine, since else all its tasks would wait for ever. On one
  machine such an order is refused.
- **A goal** goes with its tasks: murmur moves it with `Follow` when the first one begins and when
  the last one is done. Its reviewer did not work on any of its tasks if there is such an agent.
  Only the Human finishes a goal, and cancels its open tasks with it. Nobody works on a goal itself,
  so the lead hears it if the review gives it back. When a goal is done in which work was done twice,
  the lead is asked once for a sentence for the room's text (`tasks/lead.rs`).
- **Told too early.** Two agents can hear in the same moment that they can begin, and then the first
  one holds the other back. `was_told_too_early` finds the other when nothing holds it any more, and
  the machine of the lead gives it the task again.
- **Risky work** (`TaskPlace::careful`) needs an `Allow` for its text and for that risk, and only the
  Human accepts it. A risk that comes later makes the yes void. An agent can make work riskier and
  never less risky.
- **The command that checks a project** (`Change::Program`, `tasks/program.rs`): the agent runs it,
  and murmur only looks at what the hooks noted. Claude Code runs `PostToolUse` for a command that
  ended well and `PostToolUseFailure` for one that did not (tried with 2.1.358). A command in
  the background counts as nothing. murmur never runs it: an agent can change what the command
  does, and would get around its own permissions. What murmur saw is `TaskAct::Checked`, written in
  one step with `Finish`. Changes through a shell command such as `sed -i` are not seen.
- **Which states are skipped** follows from the checks (`FlowRules::states`, `skips.rs`). The same
  function gives the words for the Human and for agents, so nobody waits for a state that is off.
- **What each part of a task in Plane means** is one table (`plane_rules.rs`), for agents and the guide.
  murmur writes all of them (`plane/fields.rs`, `goals.rs`, `order.rs` in the daemon), and what Plane
  says counts (`Paced::meet`). Each act writes its fields in the same request as the state. What
  follows a new task at once goes into the request that makes it (`Desk::said_with`).
  - **Goal and module**: the machine that reads keeps them the same, whoever made the goal. The
    module has an external ID from the goal, so two machines make only one. An item goes into the
    module once, so that what the Human takes out stays out as long as that daemon runs.
  - **Order**: Plane tells relations only with one request for each task. So the reader asks for one
    at a time, when nothing else is due, for tasks that changed and that nobody began
    (`PlaneTiming::order`). A difference becomes an act of the Human (`Engine::ordered_in_plane`).
    `Plan::ever` holds all that ever came before a task: version 1 of the API cannot remove a
    relation, so one that the lead took back is still there and is not new.
  - **Estimate**: a step of the scale stands for a range of time (`Estimate`). The expected time in
    the log stays if it fits into the range, and else the time of the step counts.
  - **What a project has turned off** is in `PlaneLack::off`. A refusal about modules or relations
    never refuses the act itself (`softly`).
- **Which task goes first** (`TaskInfo::turn`): the priority, then the due date. The message with a
  task waits while the same worker has one that goes before it and that nothing holds back.
- **A check of one task** (`murmur_proto::gate`, `board/gates.rs`, `tasks/gate.rs`): `TaskAct::Gate` is on,
  off or once, and wins over the project (`RoomSettings::rules_at`). Only the Human writes it. It comes
  only through `TaskAsk::Gate`, which asks for the PIN if less is checked, and `TaskAsk::Act` refuses
  it. `Once` ends when the task is past the check (`Check::is_past`). A goal keeps its own, and each
  task that comes to it later gets them.
- **Checks with a commit** (`murmur_proto::still_valid`): `TaskAct::Ran` names a command, a commit and
  how it ended. The tool `task_check` asks first, and says "still valid" if the same command passed on
  the same commit. Only the daemon can set `seen`, for a command that it saw end well.
- **Phases** (`murmur_proto::pace`, `board/pace.rs`, `tasks/pace.rs`): `Change::Pace` holds the phase and
  the rule of a project. `ProjectPace` is worked out from the board, so all machines agree.
  `may_test` is what one agent may do. `TaskAct::Written` says that a task is written: it stays In
  work, and its worker can begin the next one. `next_phase` says when murmur changes the phase, and
  only the machine that acts for the room writes that. The daemon tells agents, and holds back
  only the message with a new task. It cannot hold back a command, and no text may say so.
- **Time** (`murmur_proto::clock`, `board/spent.rs`, `tasks/clock.rs`): `TaskTime` has the due date, the
  expected time, and where the time went (`SpentOn`). A day ends by UTC, so it ends at the same moment
  on all machines. The due date is the target date in Plane. The expected time is exact only in the log.
  Each reminder about time has a token that is kept in `tasks_told`, so it is told once.
  `FlowTime` adds the times up for a project, and `Loss` names the largest one besides the work.
- **Two agents in one copy of the files** (`board/copy.rs`): the machine of a worker holds its task
  while another agent there works in the same copy, by the nearest folder with `.git`. Only that
  machine knows, so other machines show the task as given and not yet begun. A task that waits, or
  whose agent is off, holds nobody.
- **Handover** (`tasks/handover.rs`): the message to a new worker says who had the task, and where
  its files are. What agents said is in the marked lines.
- Entries about a task are deleted together, a month after it was closed and is in Plane.
- `due` is a pure function: what time, absence and lost roles mean for a task.

The daemon does the rest, in `murmur-daemon/src/tasks`. Nothing there has to be right for the
state of a task to be the same everywhere.

- One machine acts for all: that of the lead, or without it the one with the lowest ID that
  is there. Two that act at once do no harm, since only the first act fits. A message with
  a task is the lead's, though, and only its own machine writes that: whoever gets it has a
  receive policy for the lead. Until then the task has `Waits` with "the lead's machine".
- What the next agent needs is a message in the log, written in one step with the act. The
  worker has begun once its Claude has that message.
- All else is news, as one message that is in no log. Each machine keeps what its agents were
  told of each task (`tasks_told`) and compares it with the tasks as they are. So nothing is
  lost or told twice after a restart, or when the lead or the machine with the page changes.
- `plane::take_news` is only used for `Happened::Wish`, since a label that murmur took away
  shows nowhere else. It is kept in `tasks_chosen` and goes to the others in `Facts::chosen`.
- `TurnEnd` is kept too, and goes in `Facts::turns`. Without it an agent counts as silent a
  minute after its turn ended. `Silent` stays until the agent acts on a task, or gets
  another one. All others end with its next turn.

### What agents know, and the end of a turn

`SessionStart` tells an agent its address, room, project, roles and open tasks. Later the
hooks for a prompt and for a message that wakes it tell only what changed. For that,
`<pid>.told` beside the note of its Claude keeps a hash of each part. Compaction starts
over with everything. All of it has fixed limits, tested with the longest names and texts,
1,200 bytes for tasks. Text from Plane is always in a `<murmur-task>` frame with marked lines.
The texts about how to work have a hook of their own, see [Context texts](#context-texts).
In the message that hands a task on its lines are marked as well, since that message can be
the Human's.

Claude Code starts the two `Stop` hooks at the same time and waits only for the first:

| Hook | Does |
|---|---|
| `murmur hook stop` | Reports the end of the turn. If the agent has a task in work, or one to review, that nobody explained, it reports that the agent works again and holds it back once with a reminder. |
| `murmur hook wait` | Waits in the background (`asyncRewake`) and wakes Claude with a message. It cannot hold back a turn. |

- If the reminder comes first, the old waiting hook goes on until the next end of a turn
  starts a new one. The daemon then answers the old one with nothing, and it ends quietly.
- If the daemon is not there, the waiting hook of a Claude that murmur knows tries again for a
  minute. Else a turn that ends during an update would leave its agent asleep.
- If a message comes first, Claude gets both. The waiting hook reports later on purpose, so
  that the agent is shown as working in either case.
- Nobody is reminded when `stop_hook_active` is true and murmur did not begin the turn, when something runs in the background
  or is scheduled, or when Claude Code does not say whether it does. If the task is still
  open after a reminder, the turn ends with `TurnEnd::Silent`, and nothing more is said.
- Tried with a real Claude: both hooks run at once, the waiting one is not among what runs in
  the background, and `stop_hook_active` is true after a reminder. It is true as well at the
  end of a turn that the waiting hook began, which is how most tasks arrive. So that hook
  leaves a note (`woken.rs`), and the next end of a turn takes it away and reminds.

The tools for the room and tasks send only requests that need nothing, or `ChangeAsk::Ask`,
where the daemon decides by the change itself. A test holds them to that. Not even the names
of what only the Human or murmur does, such as allowing a task, exist there.

### Context texts

What tells agents how to work. Three texts, and each has one place:

| Text | Where it is | Who writes it | Who can read it |
|---|---|---|---|
| global | `Event::Context(Set)` without an agent, in every room of the Human | the Human | their machines |
| room | `RoomSettings::rules`, with purpose and done | the owner of the room | everybody in the room |
| agent | `Event::Context(Set)` with an agent, in its room | the Human of the agent | their machines, others after `Shown` |

- **Order.** Global, room, agent. The later one wins, and what the Human says directly comes
  before all. In the room of another Human the room comes first, so that nobody else's text
  wins over that of the agent's own Human. No text gives a right.
- **Old data.** The rules of a room are its text, so what was written before still counts.
  An older version keeps the new entries as `Later` and loses nothing. Its agents get only
  the texts of the room, and `ContextInfo::notes` names the machine.
- **Limits.** 4,000 characters for each text, 500 for a reason. 20 versions of each.
- **Who writes.** `Set` from an agent becomes a proposal, also `rules` in `RoomAsk::Change`.
  A Human without a shown PIN is `Author::Somebody`. They cannot replace a global text that
  was written with a PIN (`context.unproven`), since a room without a PIN would open all others.
- **Two at once.** A writer names the version they saw (`over`). If it is not the one of now,
  the daemon refuses (`context.changed`). If two machines could not hear each other, the later
  entry counts, and it is marked `unseen`, so that the screens show the other one.
- **Global in several rooms.** A room is a log of its own. The daemon copies the newest global
  text into each room of the machine that lacks it (`contexts/spread.rs`), and keeps it in
  `contexts.json` for rooms that come later. A version has the same ID in each room.

**How it reaches Claude** (`ContextTexts` in `murmur-proto` makes the words, for all):

| Way | For whom | What to know |
|---|---|---|
| The hook `context` at `SessionStart` | every agent | Up to 9,000 units, since Claude Code puts more than 10,000 into a file. The longest texts are cut, with a note. The tool `context` has all |
| The same hook at `UserPromptSubmit`, and the message that wakes an agent | a change | Only what changed. `<pid>.how` keeps a mark of each text. If it does not fit beside a message, the agent is told to read it |
| `--append-system-prompt-file` | every new Claude that murmur starts, in the background or in a window | Global and room. The file has mode 0600, so nothing is in the list of processes. The text for one agent comes from the hook. The marks go along in `MURMUR_CONTEXT`, and the hook leaves out what is in the prompt. A session keeps the prompt with which it began, and takes no other when it is resumed. So murmur remembers the marks, and gives them along when it starts or wakes the session again |
| `SubagentStart` | subagents, if the Human wants it | Off by default, since each of them then costs the tokens again |

`murmur claude` adds no system prompt: a new session is in no room yet, and Claude Code sends
the prompt of the beginning again when a session is resumed, also after a change. A session
that began with an older plugin gets the texts from the other two hooks.

**Proposals** (`Wished`, `Answered`). For an own text they come from agents. Another Human of
the room can propose a text for one agent, never for the global text or the room.

- The owner sees who asks, the present text and the whole result, on every machine. A yes names
  the version that they saw. They can accept another text, or refuse with a note.
- The one who asks does not get the present text, unless it is shared. `Add` works without it.
- One open proposal for each asker and text, 10 in a day, and none for a day after the same was
  refused. Every machine checks this when it reads the log, so a changed murmur cannot flood.
- The one who asked is told for 7 days, or until `Seen`. An agent hears it with its texts.

**Help from Claude** (`ContextAsk::Help`). The daemon keeps no conversation: the client sends the
earlier turns along. It runs `claude -p` as the router does, without tools, and answers with a
whole text and a note. Nothing is saved.

- With `folder`, it runs on the machine of the agent, in that folder, with `Read`, `Glob` and
  `Grep` only and without the settings, hooks and servers of the project. Files that usually
  hold secrets are denied.
- Without it, it runs here. If there is no Claude or no login, another machine of the Human does
  it (`PeerAsked::Help`), which needs the same version. That starts a Claude there, so it needs
  what a start needs: the open yes for starts on that machine, and a proof of the PIN. A machine
  without the yes is left out, and the Human reads which one that was.
- 180 seconds at most, three at once. `StopHelp` ends it, and so does a client that goes.

**The editor** (`views/texts` in the window, `page/context` on the page). One for all three texts.
It reads the text again every 15 seconds. What is not saved stays in `texts.json` while the window
is hidden, and the page asks before it closes. If another text was saved meanwhile, both are
compared line by line (`kit/diff.rs`, `context/diff.js`), and the Human keeps one. The text of
Claude and those of others go into the editor or count only after the Human pressed a button.

### Removed conversations, templates and updates

- A removed conversation ("Hide chat" on the screens) is left out of lists on all machines of the Human, and comes
  back with a newer message. Nothing is deleted.
- `Template { body: None }` deletes one. A template only wishes for settings that need
  the Human: `Engine::use_template` writes the texts of the room and asks for the rest
  with `ask_change`, also if the Human uses it.
- A template also wishes for limits, the way of checks, who finishes tasks and the model of new agents. Such
  a file has form 2. One without them has form 1, which an older murmur reads too. It has no agent,
  machine, person, project, key, password, PIN, message, or command of a project.
- A new room knows no template of another one. So `RoomAsk::BeginWith` brings the whole template and keeps
  it there. `by_human` stays as it was: texts that an agent saved do not become the Human's.
- Three templates are part of the program (`docs/templates`). A body in the log is checked
  like a file from elsewhere (`Template::read`), and left out if that refuses it.
- One answer about a new version counts for all machines. "Later" asks again after a day.

## Several rooms and other Humans

    human 1--* room (owns)      human *--* room (invited)
    machine *--* room        agent *--1 room

- **Several rooms on one machine.** Each has its own machine key, database, files,
  PIN and connections, so nothing can pass from one to the other by accident. They share
  the daemon, its UDP port and its local socket. The first one stays in the data folder
  itself; others are in `sessions/<id>`. The TLS server name says which room a
  connection is for. A machine that names none gets the first, as older versions do.
- **Local clients** choose a room for their connection. Without a choice it is the
  default one. What a Claude instance asks goes to the room its agent is in.
- **An agent is in one room.** Adding it to another one is refused until the Human
  moves it, which ends its membership and open messages in the old one.
- **Humans in a room.** The one who created it owns it. Machines that join with the
  password belong to the owner. An invitation names another Human; machines that join
  with it belong to them. Whoever admits a machine signs whose it is, before admitting it.
  A machine that uses an invitation says so itself first, in its very first entry. If it
  is then admitted as somebody else's, it is not in the room at all, so an owner cannot
  take over a machine they invited.
- **Invitations.** A code that lets one machine in and ends after a day. If the answer is
  lost, that machine can use it again as long as nobody removed it; no other one can. It
  takes the place of the password in the same exchange, so it never crosses the network.
  An invited Human never learns the owner's password, and can add further machines of their
  own. Such a code makes a machine theirs, so it says so, and is refused until the Human
  confirms it.
- **Each Human decides about their own.** Approvals, policies, restarts, updates, renaming
  and removal count only if a machine of the same Human signed them. The receiving
  machine checks this; the screens only follow. The owner can also remove any machine from
  the room, and alone changes its nets. Only its machines give the lead on. A message
  from a Human skips approval only for their own agents. For all others it is a message
  like any other, and so is a task that lets agents work together. A task reaches the
  agents of another Human only if one of its own Human's hands it to them.
- **Names and groups.** A machine of the owner keeps its name; an invited Human's with the
  same one gets a part of its key appended, whatever time it claims. The same goes for the
  names of Humans. An invited Human's agent gets what is written to `@all`, under their rule.
- **Files** go to another Human only with a message to them. Naming a hash is not enough,
  since that would tell whether this machine has a file.
- **PIN.** Each Human has their own in each room. Its hash, and the password's verifier,
  are sent only to machines of the same Human. The page cannot set the first PIN in
  somebody else's room, nor accept an invitation without the PIN of the room that
  keeps the page. A lost phone could otherwise bring machines in. An invited Human
  chooses a password of their own with `murmur password`. Without it, the first PIN needs none
  while they have one machine there, and is refused while they have several.
- **What others see.** Members, roles, the lead, and names and activity of agents.
  A message, its reason and its progress go only to the Humans whose machines send or
  receive it. Clips, questions and answers stay with their Human, as do folders and titles
  of agents. In place of anything else a machine is told only that an entry exists,
  without its hash, since a short text could be guessed from that. A machine that lacks an
  entry for this reason passes that on only to machines of its own Human.
- **Copy and paste** is a tool for the Human, not for agents. It works between all
  machines of one Human, never asks, and never reaches another Human. What agents send,
  files included, goes through the receive policy of the agent that gets it.
- **Shared agents.** A Human can give another one access to their agents in a room: to look, to
  answer, or to do nearly all. It is an entry (`Event::Share`) signed by the owner's machine,
  for named machines and a limited time. The access is not a membership: the guest's machine
  stays foreign and gets none of the owner's log. Every few seconds it asks each shared
  machine for a view (`GuestAsk`), and keeps that in memory only. The owner's machine looks at the
  access for every single request, by its own clock, and does the work itself. It writes
  down who wanted it (`Event::GuestDid`), so the list survives a restart. A start, a looser
  policy and a removal become a proposal to the owner (`Change::ForGuest`), unless the owner
  allowed that kind before. A start always uses the former options of the agent. Files go to
  a guest only if a message of the owner's own that they can see brings them.
- **Versions.** Older ones do not know whose machine is whose. An invitation needs every
  machine of the room to be new enough, and afterwards older ones are turned away.

### Chats between people

Two people of a room write to each other with `Event::Personal`, which names the person it is for
(`None` is the owner). Its content is `PersonNote`: what was said, or a mark up to which entry of each
author a person has everything (`Got`) or looked at it (`Read`). The marks come from the machines of
the receiver, so "delivered" means that one of them has it, and not that it was sent.

- **Who gets it.** `privacy::sight_of` gives the entry only to the machines of both people. Everybody
  else gets the sealed entry without its body, and a machine passes on only what it can read, so no
  third person can hand it on. Files follow the same rule (`may_fetch`).
- **Agents.** `Engine::item` returns nothing for these entries. So no history, search, inbox, tool or
  hook has them. `person_page` is the only way to them, and `human/people.rs` refuses each request of
  an agent, besides the rule table. The status has counts and times, but no word of a chat. The list
  of transfers calls their files "a file between people".
- **Names.** The author of an entry is the machine that signed it, and its Human follows from the
  membership. Nobody can write or mark something as read in the name of somebody else.
- **Block.** `Event::Bond` is between the machines of one Human. After `PersonBond::Blocked`, they
  show nothing newer of that person, fetch none of its files, make no sound and send no marks. The
  other side is not told. After the end of the block, the marks and the messages come at once.
- **Other versions.** Each machine says in its facts whether it knows these chats. A murmur before
  that keeps the entries and shows them after its update. It cannot pass them on to other people's
  machines, because it withholds what it cannot read.

The page loads the chats as a script of their own (`page/persons/`), and the window has them in
`persons.rs` and `views/persons.rs`. Messages with files go over `/api/person`, which takes uploads
and never paths.

### Agents that people lend each other

A wish for an agent, its answer and its end are `Event::Bond` too: `PersonBond::AgentAsked`,
`Answered` and `Ended`. So only the two people have them, and they stay as long as the room.
`lend.rs` keeps them as they come and judges them when somebody asks, so their order never matters.

- **What counts.** Only the person who was asked can answer, and only to the one who asked. The answer
  carries the mark of the wish that was on the screen, as `Settled` does. An answer to a wish that is
  not there, or that has other words, counts for nothing.
- **Two answers.** A no wins over a yes, and an end over a yes. Of two yeses the first one counts. So
  two machines that say yes at once lend one agent, and an old yes cannot come back after an end.
- **Which agent.** The machine of the agent notes which Claude session it lent (`pin_loans`). Another
  session that gets the name later is not lent. A new name of the same agent changes nothing.
- **What they can do.** `lend/access.rs` gives the same kinds of access as `share.rs`, and
  `guest_verdict` looks at both. Without access to the machine, the guest sees only the lent agents and
  only messages with them since that moment.
- **Limits.** 3 wishes wait for one person, and 10 come in a day. The sender checks this, and the
  receiver too, because a changed murmur can send more. A wish ends after 7 days.
- **Who can do it.** `PeopleAsk::Lend` needs the password each time. Agents can do nothing of this:
  `human/people.rs` refuses them, their inbox leaves wishes out, and a program that did not log in gets
  no reason.
- **Block and remove.** Blocking a person ends all loans with them. Who left the room has none.

### People on the same net

`murmur-proto/src/around.rs` has the questions, `murmur-daemon/src/around/` both sides, and
`murmur-engine/src/knock.rs` what an owner got. Two people who share no room have no log together.
So the question goes over the connection that `murmur login` uses, before anybody is in a room
(`JoinerMessage::Net`, `HostMessage::Net`).

- **What is shown.** Nothing at first. The name is a setting of the machine (`around.json`), and the
  room has one of its own (`PersonBond::RoomShown`). A machine that shows nothing answers as one that
  does not know the question.
- **Who asks.** The name in a request is what somebody typed. So the card also shows the source: the
  account that the net names for the address, or the address. Limits and blocks count by source.
- **A request.** `Knocked` is a bond to the own person, so only the own machines have it, on all of
  them. It holds the key of the machine that asked. The first yes counts, and a no wins over it.
- **The yes to join.** The machine that was asked makes one invitation, once, and gives it only to the
  key that asked. It is bound to the name that was on the card, and ends after 1 day. The asker asks
  again every 20 seconds while a request waits, and then enters the room only when the person says so.
- **The wish for an agent.** It carries an invitation to the room of the asker. On a yes, the machine
  of the owner enters that room, and the wish of the section above is written there. The agent and the
  access are chosen there, so a yes alone gives nothing.
- **What is refused.** An invitation that would make a machine one of the other person's (`is_own`) is
  refused on both sides. An answer counts only for a request in `around.json`, from the machine that
  was asked. A name that is in the room already is refused, so nobody can look like somebody else.
- **Limits.** 3 open requests and 10 a day for one source, 30 a day for a room. A request to join ends
  after 7 days, and one for an agent after 1 day. Who is blocked hears the same as at the limit.
- **Agents.** `AroundAsk` is for people only (`rules.rs`). The yes needs the password each time, and so
  does the wish for an agent, since both give out an invitation.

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

## Boxes and the progress card

`murmur desktop` also draws cards at a chosen place of the screen: murmur's own notification boxes, if
the Human chose them, and the progress of files (`murmur-desktop/src/overlay/`). The settings are
`ScreenSettings` in `settings.json`, changed with `LocalAsk::Screen`. `LocalAsk::TryScreen` shows a
sample.

| Where | How |
|---|---|
| X11 | Windows that the window manager does not manage, with an input shape as large as the cards |
| Wayland with layer shell | A surface in the layer `Top` without keyboard |
| Windows, macOS | A second process, `murmur cards`, which the desktop part starts and which ends with its stdin |
| GNOME on Wayland | No layer shell. One notification of the system changes with the progress |

- No card takes the keyboard. On Windows and macOS a click gives the focus back at once.
- All surfaces belong to a process or a connection that ends with murmur, so none stays behind.
- On X11, boxes go to the system notifications while a locker or another window fills the screen.
  Elsewhere the desktop keeps the cards below the locked screen, and murmur does not know that it is
  locked. On Wayland they are also below a fullscreen window.
- A press in the first half second is ignored, since a box can appear under a pointer that moves.
- Cards appear after 0.7 seconds of a transfer. A failure with its `why` appears at once and stays.
- Only the desktop part draws. Other processes of murmur give it their words over its socket.

## Notifications

Every event goes to the best channel that works, in this order: cursor badge,
murmur's own box if the Human chose it, system notification, status bar item, then the next CLI command's output. A
channel that fails is skipped and reported by `murmur doctor`. Approval requests
always also use a system notification, and stay listed until answered. On Linux
that notification closes after 15 seconds.

Each machine has its own setting, in Settings or with
`murmur config set notifications`:

- `simple`, the default: no buttons. A click opens murmur, where the reason stands.
- `buttons`: Allow and Deny in the notification. dunst shows them in a menu that
  takes the keyboard.
- `off`: none. Requests wait in murmur, the status bar and the next command's output.

## Viewer

`crates/murmur-view` finds out what a file is and gets its text, its rows or its pages, for the
window and for the page. The files come from other people, so nothing of this runs in the daemon or
in the window. `Viewer` starts murmur again as `murmur view-file`, which the help does not show. That
process gets the file as its input and writes the result as its output. It opens no other file.

- The first bytes say what a file is, and only then its name. HTML and SVG are only ever shown as
  their source.
- `hayro` draws the pages of a PDF, without `unsafe` code of its own. It brings fonts for files that have none.
- Limits: 10 seconds, 32 MB for a PDF or a document, 1 MB of text, 5000 rows, 500 columns,
  40 million pixels for a page, and 50 MB for everything that is unpacked from a document. On Linux
  also 2 GB of memory. The process cannot make a file larger, and leaves no copy of its memory.
- A crash or an end by the limits is an error that says to save the file instead.
- `exact` says that writing the text or the rows again loses nothing. Only then can the file be
  edited.

`GET /api/view/…` of the page has the same checks as `/api/file/…`. The daemon is asked for the file
each time, so it also decides each time who may read it.

`GET /api/media/…` sends sound and video in parts, with `Range`. The type comes from the bytes of the
file and is one of a fixed list, so anything else is refused, and HTML or SVG can never run. The
policy of the page has `media-src 'self'` for it, and nothing more. A player asks many times, so one
copy stays for 5 minutes after the last part. It belongs to one phone, one room and one state of the
PIN, and goes when the phone is revoked. At most 3 copies are kept, and 8 parts are sent at once.

The screen on the page is `page/viewer`, which the page loads with the first file that is opened
(`openFiles` in `shell.js`). It is the only way to open a file or a picture:

- `source.js` decides what to ask for. Sound and video go to their own route, and a file above 32 MB is
  refused before the computer copies it. A picture that is not sent yet never leaves the page for this.
  All other files that are not sent yet are read through their upload.
- Each kind is a `content` with an `element` and what it can do: `find`, `zoom`, `bar`, `edit`, `end`.
  `sheet.js` draws the frame around it and knows nothing of the kinds.
- Everything is put on the page as text or drawn on a canvas. Pages come as PNG, at most 2 at once, and
  only those that are near. Pages that are far away take no memory. A table has only its visible cells on the
  page, and code gets its colours near the visible lines.
- A received picture is a copy that the daemon makes. The page asks for at most 960 pixels wide or high.
  A change is made to that copy.
- An editor has `make`, which gives a new file with "changed" in its name. Nothing writes to the
  original. `history.js` holds the steps for Undo. Marks keep the places of the picture as it came, so
  turning and cropping lose nothing until the new file is made.
- `mayClose` of an overlay can refuse to close. The viewer asks there once if changes would be lost.

The screen in the window is `crates/murmur-window/src/viewer`, with the same parts, words and keys.
`Viewer` in `mod.rs` holds the files and the `Goal`, which says where a changed file goes.

- `source.rs` decides what to ask for. A received file is written by the daemon into a folder with the
  mode 0700 beside the settings, which goes when the viewer shows something else. What a crash left is
  deleted after a day.
- `load.rs` does all slow work in threads: the process that looks into the file, the pages, and the new
  file. What arrives for a file that is not shown any more is dropped.
- The window decodes only pictures itself: the copies of the daemon, the pages that the other process
  drew, and the Human's own pictures.
- The window does not play sound or video. It gives the file to the program of the system, and only if
  both its name and its first bytes say that it is sound or video.
- `content.rs` has the kinds that are looked at, and `edit.rs` the editors. `sheet.rs`, `foot.rs` and
  `keys.rs` are the frame around them. `stage.rs` scrolls, and `zoom.rs` makes larger and smaller.
- While there are changes, nothing else takes the place of the viewer, such as a file that is dropped.
- The test `viewing` has a `main` of its own, because it must also be the process that looks into files.

## Window

- Nine views in three groups: Inbox, Chats, Tasks; then Machines, Rooms, Agents; then Clipboard with
  the transfers, Log, Settings. Below 900 points the list at the left becomes a bar at the bottom with Inbox, Chats,
  Tasks, Agents and More. A control is in one place only.
- `top.rs` (`topline.js` on the page) is the only line above a view. It takes the most urgent of all
  that is wrong or waits, and says how many there are. Nothing else may add a banner. Only what
  machines warn of has one more line there, because a full disk can last for days and must not hide
  what waits.
- `ProblemKind::of` in `murmur-proto` is the one place that says if an `Activity::Problem` is a
  warning or a fault. The page has the same three codes. The window finds a warning again in
  `facts.warnings` of the status with `Warning::is_told_by`, and removes its line when it is gone
  there.
- `actions.rs` (`actions.js`) is the one list of actions. The search with Ctrl+K and the list of
  keys both read it, so a new action is one more entry. Each says when it is possible.
- `kit` holds the shared parts, in both programs under the same names. Space and type keep things
  apart, not frames. A surface of its own have only what floats, a field and quoted text, and none
  lies in another. The first thing that waits has the strong names and the one filled button.
- The map is `views/map` and `moving` in the window, and `page/map` on the page, which loads it with
  Rooms. It is below the list of rooms. `layout` places the cells so that lines run only between
  them, and both programs have the same numbers. The status has all of the shown room. For the
  others, `RoomInfo.members` says only name, state and number of subagents of each agent, never what
  it does. The map draws nothing by itself: a dot moves for about a second after a message that is
  new.
- A view that shows an agent says so with `moving::agent_shown` (`data-drop`). It can then be dragged,
  held and moved with `m`. The sheet `overlays/moving` (`map/move.js`) is the only way to a move.
- The way of work is `views/way` in the window, and `page/flow` on the page. Both draw what
  `TaskAsk::Flow` says and work out nothing themselves. They read it again only while it is shown and
  something about the tasks changed. The words for stages, checks and reasons are compared by a test.
- A task goes to another stage by drag, menu or keys. All three use the same list
  (`way/moves::of`, `movesOf`), and end in the acts of the page of the task.
- Search and history are `views/seek` and `page/seek`. `Request::Find` looks in the log of the shown
  room, from new to old and in parts, so that a long log does not stop the daemon. It reads only
  entries that can have the words (`index.rs`). On the page a new search ends the request of the one
  before. The window does not show the answer of an older one.
- What an agent wrote is shown through `text::unmarked` (`unmarked`) where it is plain text, so that no
  marks such as backticks are seen.
- What is seldom done with an agent, a machine or a room is in its menu (`kit::action_menu`,
  `actionMenu`), and not on a row beside it.
- The entries of that menu are made in one place, `views/agent_acts.rs`. The button with three dots
  and the right click both read it. A list of chats says with `moving::chat_shown` where each is.
- `gone.rs` tells what is left of a removed agent. A message counts as ended by the removal only if
  the machine of the agent noted first `AgentDismissed` and then `Progress` with `Rejected`, which is
  the order in `disable_agent`. Without both in the loaded history, the general words stay.
- The Human can write directly to any agent in the room. The sender is recorded as
  the Human on that machine, never as an agent.
- Every action shows its result: queued, received, awaiting approval, delivered,
  rejected or expired. Nothing fails silently.
- Everything works from the keyboard, and state is never shown by colour alone.
- Each agent has one of 8 colours. Its own machine chooses the number when it joins (`pick_hue`,
  from the name, else the next one that nobody had), stores it and says it to the others. So it is
  the same everywhere and never changes while the agent is there. One that left holds its colour
  until all 8 were used. If two machines that do not see each other choose at the same time, two
  agents can have the same one. `theme/apart.rs` calculates that no two look alike, also with a
  colour blindness. `theme.rs` and `style/theme.css` have the colours. The sign still says whose it is.

- There is one window. A second launch asks it to come to the front, or with `--toggle`
  to hide, through a local socket of its own. On Wayland no program can raise itself, so
  the window closes there and the new launch opens another.
- It floats in the middle of the screen with the pointer, or is a pane at the right edge. The
  first is the default on macOS, the second elsewhere. i3 floats it by itself.
- Floating, it has no title bar. macOS and Windows still draw its corners, edge and shadow, and
  murmur does on Linux (`chrome.rs`). On macOS it is an accessory: not in the Dock nor in
  Cmd+Tab. It never closes because another program gets the focus.

What is pasted into a message, in the window and on the page:

- Addresses of files are attached. The toolkit of the window knows no copied files, and says
  nothing at all if there is neither a text nor a picture. Then, and when a pasted text can be the
  name of a file, the window reads the clipboard itself, for 0.6 seconds at most.
- A picture, and a text of more than 20,000 letters, becomes a file. The window keeps it in
  `pasted/` beside its settings, for this account only. Removing the file from the message deletes
  it. At the next start, the window deletes those that no draft uses.
- A file that is gone or cannot be read stops the message, and its card says why.

A press of the shortcut while the window still opens does not hide it.

## Platforms

On Wayland the clipboard is used through the data-control protocol. GNOME has none, and
shares it with X11 programs instead, which murmur then is.

Keys on Wayland are pressed through the virtual keyboard of wlroots, and the list of windows of
wlroots says which one is in front (`press/wayland.rs`). Both are needed, since the keys depend on
the program. The RemoteDesktop portal of GNOME and KDE can press keys, but it does not say in which
window, and then a file could go into a terminal. So murmur does not use it. Wayland tells no
times: the desktop part watches whether something was marked or copied last, and writes that into a
locked file in `XDG_RUNTIME_DIR` (`clipboard/wayland_order.rs`). If nobody watched, the copy counts.

Lines of a text end with one character between machines. On Windows murmur changes that at the
clipboard (`clipboard/portable.rs`).

| | Linux + i3 | Linux other | macOS | Windows |
|---|---|---|---|---|
| Daemon, CLI, MCP | yes | yes | yes | yes |
| Notifications, clipboard | yes | yes | yes | yes |
| Hotkeys | yes | yes, see below | yes | yes |
| Window | yes | yes | yes | yes |
| Cursor badge | yes | no | no | no |
| Own boxes, progress card | yes | with X11 or layer shell | yes | yes |

Default hotkeys: `Ctrl+Alt+Super` with `C` (share the clipboard), `+` (add to it),
`V` (paste what was copied last) and `M` (open or hide the window). Setup suggests the
first set that nothing else uses, and accepts others. They are the same on all systems.

How they are set depends on the desktop (`murmur_desktop::hotkeys::Place`):

- i3, GNOME and COSMIC have settings for them, which run murmur commands. No process waits.
- Elsewhere the desktop part runs `murmur keys`, which waits for them: through the desktop
  portal on Wayland, and through the system on macOS, Windows and X11. It starts again
  when the settings change, and leaves in `hotkeys.json` what became of them, so that
  `murmur hotkeys` never claims that keys work which another program holds.

All of them end in the same commands, such as `murmur copy --notify`. `murmur hotkeys test`
uses this: while it runs, a file `hotkeys-test` with its end time is in the data folder. Those
commands then add a line to it and do nothing else. So one test covers the whole way of a key
on every desktop, and a test that was killed ends by itself.

Older versions set up Ctrl+Alt+Shift, Super+Alt+Shift or both (`Hotkeys::are_old`).
`murmur hotkeys refresh`, one of the steps after an update (see "Updates"), changes exactly these to the
usual set. Lines that the Human edited stay. If one of the new
keys is taken, the old set stays whole. `is_settled` in `hotkeys-update.json` then keeps later
updates from doing it again, so the old keys can be a choice. `keys_settled` in `moving-on.json` says the
same, since 0.8 does not keep the other one. What became of it is in `hotkeys-update.json`, for `murmur update` and `doctor`.
