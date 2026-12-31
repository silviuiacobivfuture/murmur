# Updates, storage and removal

This page is about the care of murmur itself: new versions, names of machines, space on the disk,
settings, and how to remove it. Most of this works by itself. You need this page when murmur asks
you about a version, when the disk is full, or when you do not want murmur any more.

## Update

| Command | What it does |
|---|---|
| `murmur version` | Shows the version on this machine |
| `murmur update --check` | Tells you if there is a newer version |
| `murmur update` | Installs the newest version on this machine |
| `murmur update --everywhere` | Updates all machines of the room |
| `murmur update --machine laptop` | Updates only that machine, from here |
| `murmur update --rollback` | Goes back to the version before the last update |
| `murmur update --version 0.5.0` | Installs this version, also an older one |

murmur installs only signed releases. If the new version does not start, the old one comes back by
itself. After an update, start new Claude sessions, because Claude keeps the old plugin while it
runs.

An update also brings the keys and the Claude Code plugin in order, on every machine. `murmur
update` shows one line for each, and says how many Claude sessions you must start again. If the
keys fail, `murmur doctor` on that machine says why.

If a machine is away, it updates when it is back. On a machine with 0.1.0, you must type
`murmur update` once by hand.

### When murmur asks you

murmur looks for a new version once a day. It asks you once, for all of your machines. It installs
nothing before you say yes, and it sends nothing about you.

```
murmur update --later
murmur update --skip
```

`--later` asks you again in a day. `--skip` leaves this version out, and murmur asks again when
there is a newer one.

An agent cannot answer for you. Inside Claude Code, only `murmur update --check` works for an
agent. To update from there, type `/murmur update` yourself.

## Machines with different versions

Machines work together only if they have the same version of murmur. When two versions differ,
murmur asks you once for all machines. You can see each machine with its version, and update them
all:

```
murmur machines
murmur update --everywhere
```

Until all machines have the same version:

- **These wait:** messages with their files, answers, questions and tasks. They show for what they
  wait ("waits until laptop has 0.4.0"). After the update they arrive in order, and none is lost.
- **murmur refuses these immediately:** a paste of what another version copied, the start or
  restart of an agent there, and the move of a role.
- **These work:** update, deny, remove a machine or a phone, and change the password or the PIN.

If a machine never comes back, remove it with `murmur machines remove`. Only its owner can update a
machine of another Human.

## Your machines

```
murmur machines list
murmur machines rename laptop travel
murmur machines remove travel
```

- `list` shows the machines in the room. `murmur machines` alone shows the same.
- `rename` gives a machine another name. The addresses of its agents change too: `web@laptop` is
  then `web@travel`.
- `remove` takes a machine out of the room permanently. It keeps what it already received. To come
  back, it must join again.

## Storage

murmur removes old data by itself, the oldest first. If you change nothing, it keeps:

- 1,000 messages for each agent, and 1,000 clips
- at most 1 GiB of history
- everything of the last 8 days
- 10 GB of files from other machines

Files up to 1 GB come by themselves. Larger files come when you ask for them. You can change these
limits on each machine:

```
murmur storage show
murmur storage keep --messages 5000
murmur storage keep --clips 200
murmur storage keep --files 50GB --largest 200MB
murmur storage keep --largest 0
```

- `show` shows what this machine keeps, and the limits. `murmur storage` alone shows the same.
- `--messages` is for each agent. `--messages` and `--clips` also accept `all`.
- `--files` is the space for files from other machines.
- `--largest` is the largest file that comes by itself. With `0`, a file comes only when you ask.

**A smaller limit deletes older data on this machine.** murmur asks you before it does that.

## Settings of this machine

`murmur config` shows the settings of this machine. `murmur config set` changes one of them. Each
machine has its own settings.

| Setting | Values | What it does |
|---|---|---|
| `notifications` | `simple`, `buttons`, `off` | How murmur tells you that something waits. The default is `simple` |
| `cursor` | `all`, `files`, `clips`, `off` | What the small badge beside the pointer shows, on Linux with i3. The default is `all` |
| `update-check` | `on`, `off` | If this machine looks for a new version once a day. The default is `on` |
| `fast-sending` | `on`, `off` | Faster files over poor connections (experimental). The default is `off` |

```
murmur config
murmur config set notifications buttons
murmur config set cursor files
murmur config set update-check off
murmur config set fast-sending on
```

`murmur docs screens` tells you more about notifications.

### Faster sending (experimental)

With `fast-sending`, files leave this machine much faster over connections that lose packets, such
as poor Wi-Fi. It can make other traffic on the same connection slower. The method, called BBR, is
not proven yet. Set it on the machine that sends.

## murmur in the background

murmur runs in the background and starts when you log in. You need these commands only if you want
to change that:

| Command | What it does |
|---|---|
| `murmur service status` | Shows if murmur runs, and if it starts at login |
| `murmur service start` | Starts murmur now |
| `murmur service stop` | Stops murmur until the next start or login |
| `murmur service restart` | Restarts murmur |
| `murmur service enable` | Starts murmur now and at every login |
| `murmur service disable` | Does not start murmur at login any more. It runs until you stop it |

While murmur is stopped on a machine, its agents get no messages.

## Remove murmur from Claude Code only

```
murmur plugin remove
murmur plugin install
```

`remove` takes the murmur plugin out of Claude Code on this machine. When you start
Claude again, it does not know `/murmur`. The machine stays in the room, and murmur continues to
run. `install` adds the plugin again.

## Remove murmur

On the machine from which you want to remove it:

```
murmur uninstall
```

This stops murmur. It removes the service, the hotkeys, the Claude Code plugin and the program.
Then it asks if it must delete the data too: the history, received files, settings and keys.

- If you keep the data, the machine stays in the room. If you install murmur again later, it
  continues where it stopped.
- **If you delete the data, the machine leaves the room. You cannot undo this.**

In a script, `murmur uninstall --yes` keeps the data. `murmur uninstall --yes --delete-data`
deletes it.
