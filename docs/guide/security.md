# Security

This page tells you what murmur protects, what it cannot protect, and what to do when you lose a
machine. Read the part about the PIN before you let agents work without your yes.

## What murmur protects

- murmur encrypts everything between your machines from end to end. There is no server.
- A machine needs your murmur password to become yours. The password never crosses the network. After
  that, machines know each other by key.
- What an agent does stays on its machine. Only you can look at it. See `murmur docs agents`.
- It is not enough to be on your tailnet. Unknown machines and phones get nothing.
- A room belongs to one trusted net, and machines take part only on that net. Each change of nets
  needs your murmur password. See `murmur docs nets`.
- murmur encrypts history, files and settings on the disk.

## What murmur does not protect

- Programs that run as you can read what you can read. Your agents can do that too.
- murmur does not change what Claude Code may do. Each Claude keeps its own permission settings,
  also when another agent asks it for something.
- A program that runs as you can read the files of murmur. So it can act as a device that is signed
  in on the page. A PIN for the room prevents that it accepts in your name.
- If an agent can use your own SSH keys, it can open your other machines without murmur.
  `murmur docs ssh` tells you what helps.
- What an agent says is only text. An agent can be wrong, or somebody can mislead it. Thus murmur
  shows who wrote each message.

## The PIN

A PIN proves that you decide, and not a program. Agents run as you. If an agent runs commands
without a question, it could also run `murmur approvals allow`. A PIN prevents that.

- **For it:** agents cannot approve, write as you or change settings with murmur. One PIN is for
  all machines.
- **Against it:** you must type it for such commands. In the window and on the page, you must type
  it again after 10 minutes without you.
- **Recommended:** yes, if you let agents run commands without your yes, for example with
  `--dangerously-skip-permissions`. Also yes, if you want messages to pass without you. If not, you
  do not need a PIN.

You need the PIN also for these actions:

- allow a tool
- look at the work of an agent
- move the page to another machine
- start an agent, or allow that on a machine
- open another machine with a key of murmur, or let an agent run a command there
- see or change the settings of another machine. See `murmur docs afar`

You never need the PIN to say no. You can always deny or refuse.

Without a PIN, you cannot see the work of agents on your other machines or let murmur start a lead. You
also cannot choose `auto` or `inbox`. What you chose with murmur 0.3 still counts.

```
murmur pin set
murmur pin change
murmur pin remove
murmur pin reset
```

If you forgot the PIN, use `reset`. It asks for your murmur password. The first PIN needs this
password too, to show that you set it and not a program.

### Password or PIN?

| | What it is for | When you type it |
|---|---|---|
| Password | It is for you, and the same for all rooms and machines. It shows that you are there | Once in each terminal and window after the computer starts, on a new machine, and each time for what cannot be undone |
| PIN | It protects one room, also at an open screen and on your phone | When you decide something in that room |

`murmur docs login` tells you more about the password, and why an agent cannot use your login.

## Starting agents on your machines

You can let murmur start Claude on a machine. This is the widest permission in murmur, because a
started Claude has your rights on that computer.

- It is off until you allow it, once for each machine. "New agent" offers this when you need it.
- If a room has no lead, murmur also starts one there by itself. This start does not need the PIN.
- Each start by you needs the PIN. The machine that starts the agent checks it. An agent cannot start
- It is off until you allow it, once for each machine. "New agent" says what
  your yes opens before you give it.
- Each start needs the PIN. The machine that starts the agent checks it. An agent cannot start
  another agent.
- Agents start only in folders that you allowed, or where your agents worked before. Every folder
  is a choice of its own.
- Claude Code still asks before it uses a tool, as your settings say.
- Other people in the room can only ask you.

To take a permission back, which also removes the folders that you allowed:

```
murmur agents allow-start off --on laptop
```

## What you type to open a machine

This is for SSH and for starting agents, and when Claude writes a text for you on another machine.
The machine that you open checks everything itself. It never gets your PIN or your password, only a
proof that you know them.

| What you do | What you type |
|---|---|
| Allow it on the machine itself | The PIN |
| Allow it from another machine, for the first time | The PIN, then your murmur password |
| Allow it again after the PIN changed, from another machine | The PIN, then the old PIN or the password |
| Connect, start an agent, or say yes to a command | The PIN |
| Take it back | Nothing |

- If the PIN changes, your other machines pause both permissions until you allow them again. A
  machine that somebody took could have changed the PIN.
- If you have several rooms with a PIN on a machine, allow it in each of them within 10 minutes. A
  room that you make or enter later does not get the permission.
- If you removed a machine and it came back, allow it again.
- After an update from murmur 0.6 or older, no machine trusts the password that it has. Allow each
  machine on that machine itself, once. murmur tells you the command.

## If a request changed

A yes counts only for the exact request that you read. If another machine has a different request
with the same number, your yes does nothing there. All your machines then show a warning with the
code `request.altered`. A correct murmur never causes this, so somebody may have the machine that
asked.

1. Run `murmur requests` on the machine that the warning names.
2. Refuse the request there.
3. If you do not know why this happened, remove the machine that asked.

## When you lose a machine

Somebody who has the machine can try to guess the password and a short PIN from its files. Thus
remove the machine and change the password, on any other machine. This command does both. It shows first
what only that machine has:

```
murmur machines lost laptop
```

`murmur docs backup` has the details, and shows how you get back what only that machine had.

If your PIN does not work any more, somebody could have changed it with the lost machine. Then type your
murmur password where murmur asks for the PIN. This works for this command, for `murmur password` and
to leave the room. After that, set a new PIN with `murmur pin reset`.

Do this at once, and change the PIN too. With the right PIN, a lost machine can open each machine
where you allowed SSH, and start agents where you allowed that. A long PIN gives you more time.

The lost machine keeps what it already had, but it gets nothing new. If it served the page,
another machine does that now, and your devices do not go to the lost one. If you use Plane, the lost machine had the
key. murmur tells you to make a new one: see `murmur docs plane`. If you lose a phone, run `murmur web end my-phone`.
