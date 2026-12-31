# Security

This page tells you what murmur protects, what it cannot protect, and what to do when you lose a
machine. Read the part about the PIN before you let agents work without your yes.

## What murmur protects

- murmur encrypts everything between your machines from end to end. There is no server.
- A machine needs the password of the room to join. The password never crosses the network. After
  that, machines know each other by key.
- What an agent does stays on its machine. Only you can look at it. See `murmur docs agents`.
- It is not enough to be on your tailnet. Unknown machines and phones get nothing.
- A room belongs to one trusted net, and machines take part only on that net. Each change of nets
  needs the password of the room. See `murmur docs nets`.
- murmur encrypts history, files and settings on the disk.

## What murmur does not protect

- Programs that run as you can read what you can read. Your agents can do that too.
- murmur does not change what Claude Code may do. Each Claude keeps its own permission settings,
  also when another agent asks it for something.
- If you set no PIN, a program on the main machine can pair itself with the page, as a phone does.
  It can then accept in your name.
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
- move the main machine, or the machine where new leads start
- start an agent or a lead, or allow that on a machine
- open another machine with a key of murmur, or let an agent run a command there

You never need the PIN to say no. You can always deny or refuse.

Without a PIN, you cannot see the work of agents on your other machines or start a lead. You also
cannot choose `auto` or `inbox`. What you chose with murmur 0.3 still counts.

```
murmur pin set
murmur pin change
murmur pin remove
murmur pin reset
```

If you forgot the PIN, use `reset`. It asks for the password of the room. The first PIN needs this
password too, to show that you set it and not a program.

### Password or PIN?

| | What it is for | When you type it |
|---|---|---|
| Password | It lets a machine into the room as yours | When you add a machine |
| PIN | It proves that you decide, on a machine that is in the room already | When you decide something |

## Starting agents on your machines

You can let murmur start Claude on a machine. This is the widest permission in murmur, because a
started Claude has your rights on that computer.

- It is off until you allow it, once for each machine, with the PIN.
- Each start needs the PIN too. An agent cannot start another agent.
- Agents start only in folders that you allowed, or where your agents worked before. Every folder
  is a choice of its own.
- Claude Code still asks before it uses a tool, as your settings say.
- Other people in the room can only ask you.

If you lose a machine, remove it at once: until then, it can start agents where you allowed it.
To take a permission back:

```
murmur agents allow-start off --on laptop
```

## When you lose a machine

The lost machine knows the password. Thus remove the machine and change the password, on any other
machine:

```
murmur machines remove laptop
murmur room password
```

Do this at once. If you allowed SSH, somebody who has the machine can try to guess a short PIN.

The lost machine keeps what it already had, but it gets nothing new. If it was the main machine,
choose another one. `murmur docs main` shows how. If it had the key of Plane, make a new key:
see `murmur docs plane`. If you lose a phone, run `murmur web revoke my-phone`.
