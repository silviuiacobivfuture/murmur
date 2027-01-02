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
itself.

If a machine is away, it updates when it is back. On a machine with 0.1.0, you must type
`murmur update` once by hand.

### What each machine does after an update

Each machine brings all of its parts to the new version by itself. This also works if an older
murmur installed the update, and if nobody is at that machine.

| Part | What murmur does | What you must do |
|---|---|---|
| Start with the computer | Keeps the service file | Nothing |
| Boxes and notifications | Replaces the program that shows them | Nothing. If murmur cannot replace it, log out and in again |
| Keys | Changes the old usual keys to the new ones. One notice shows the old and the new keys | On KDE and Hyprland, the desktop can keep the old keys. Change them in its settings |
| Keys of other programs (Mac) | Looks if murmur may press keys | Switch murmur on in System Settings, Privacy & Security, Accessibility |
| Claude Code plugin | Installs the new plugin | Nothing |
| Open Claudes | Counts those that still use the old plugin | Start them again. murmur can do this for agents that it started |
| Window of murmur | Counts the windows that still have the old version | Close the window and open murmur again |
| Lead of the room | Keeps the present lead. From now on, murmur chooses each new one | Nothing |

To see what was done and what waits for you, run `murmur machines`, or open **Machines** in the window
or on the page. A machine where something waits has a sign there. Open it to see the reason and the
button.

- **Try again** runs the parts that failed. `murmur doctor --fix --on laptop` does the same. murmur
  also tries them again by itself, each half hour and when you log in.
- **Start them again** starts the agents again, each in the same conversation. On the page, each agent
  has its own button **Restart**.

murmur does not replace what you changed yourself. If you chose other keys, edited the lines of murmur
in the settings of your desktop, or edited the service file, your version stays. murmur tells you
this, and how to get the usual one.

If the computer stops during these steps, murmur goes on with them at the next start. Nothing is done
twice.

### Go back to the version before

`murmur update --rollback` goes back on this machine. With `--on laptop`, it goes back on another
machine of yours.

Before 0.9, murmur kept the key of Plane in another place. If you go back to such a version, its
rooms lose the connection to Plane on that machine. murmur names these rooms first, and asks you. No
task is lost. To connect a room again, type the key of Plane again in that room. Or update the
machine again.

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

Machines with different versions of murmur stay connected, but work between them waits. murmur asks
you once for all machines. You can see each machine with its version, and update them all:

```
murmur machines
murmur update --everywhere
```

Until all machines have the same version:

- **These wait:** messages with their files, answers, questions and tasks. They show for what they
  wait ("waits until laptop has 0.4.0"). After the update they arrive in order, and none is lost.
- **murmur refuses these immediately:** a paste of what another version copied, the start or
  restart of an agent there, and the move of a role.
- **The lead can look different:** a machine from before 0.9 can show another lead until it is
  updated. The lead that the newer machines show is the right one.
- **These work:** update, deny, remove a machine or a phone, and change the password or the PIN.

If a machine never comes back, remove it with `murmur machines remove`. Only its owner can update a
machine of another Human.

## Your machines

```
murmur machines list
murmur machines rename laptop travel
murmur machines remove travel
murmur machines show laptop
murmur machines disk laptop
murmur machines warnings laptop
```

- `list` shows the machines in the room. `murmur machines` alone shows the same.
- `rename` gives a machine another name. The addresses of its agents change too: `web@laptop` is
  then `web@travel`.
- `remove` takes a machine out of the room permanently. It keeps what it already received. To come
  back, it must join again.
- `show`, `disk` and `warnings` tell you how a machine is. The next parts explain them. Without a
  name, they are about the machine where you type.

### What a machine is and how busy it is

```
murmur machines show
murmur machines show laptop --live
murmur machines show laptop --json
```

You see the model, the system, the processor, the memory, the disks, the heat and the battery. You
also see the largest programs, and how much each agent uses. `--live` shows it again every
2 seconds, until you press Ctrl+C.

- Swap has the name that the system uses: swap or zram on Linux, swap on a Mac, page file on
  Windows.
- After "not available", you always see the reason. murmur never shows a guess. For example, most
  Windows machines tell their heat only to an administrator.
- murmur measures often only while somebody looks. At other times it looks once a minute, for the
  history of the last 24 hours. The history starts again when murmur starts again.
- Only you can see this. For the programs of another machine, the room needs a PIN.

### What fills a disk

```
murmur machines disk
murmur machines disk laptop
murmur machines disk laptop /home --again
murmur machines disk laptop --stop
```

The first command scans the disk with your files. This can take some minutes. murmur reads names
and sizes, and never what is in a file. **It deletes nothing.** The next time you see the earlier
result, with its time. `--again` scans again. `--stop` stops the scan that runs.

- The sizes are what the files take on the disk. On Windows, they are the lengths of the files.
- "Things that you may know" are, for example, build results, caches and models. They can be in
  many folders, and are part of the sizes above.
- The line "not found by murmur" is the space that is used, but that no file explains. It is in
  folders that murmur cannot read, in snapshots, or used by the system.
- murmur leaves out network drives and other disks. Scan each disk by itself.
- To scan another machine, the room needs a PIN, because names of files can say much about you.
- A Mac can ask on its screen if murmur may read some folders. You can say no.

### When a machine warns you

```
murmur machines warnings
murmur machines warnings laptop --disk 5% --memory off
murmur machines warnings --heat off
```

A machine warns you when:

- less than 10% of a disk is free, and also less than 50 GB
- a part is as hot as its maker allows, for 3 minutes
- less than 5% of the memory is free, for 3 minutes

The notice says which part is hot, how hot it was, and what its limit is. For example: "the processor of
laptop is too hot: 101 °C (limit 100 °C)". Close programs that work hard, and keep the air openings
of the machine free.

In the window, the notice is a line in amber above every view, with "Show the machine". It goes away
by itself when the machine is better.

You get one notice for each case. The next one comes only after it was better in between. Each
machine has its own limits.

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
machine has its own settings. To see or change those of another machine, see `murmur docs afar`.

| Setting | Values | What it does |
|---|---|---|
| `notifications` | `simple`, `buttons`, `off` | How murmur tells you that something waits. The default is `simple` |
| `cursor` | `all`, `files`, `clips`, `off` | What the small badge beside the pointer shows, on Linux with i3. The default is `all` |
| `agent-windows` | `on`, `off`, and with `--on` also `as-all` | If new agents get a terminal window. It is for all of your machines, and with `--on` for one. The default is `on` |
| `terminal` | `auto`, or a program such as `kitty` | Which terminal opens for a new agent. The default is `auto`: murmur finds one |
| `paste-at-cursor` | `on`, `off` | If the key for paste also pastes where the cursor is. The default is `on` |
| `stream-keys` | `on`, `off` | If the keys work on the computer that Moonlight shows. The default is `on` |
| `update-check` | `on`, `off` | If this machine looks for a new version once a day. The default is `on` |
| `fast-sending` | `on`, `off` | Faster files over poor connections (experimental). The default is `off` |

```
murmur config
murmur config set notifications buttons
murmur config set cursor files
murmur config set terminal kitty
murmur config set paste-at-cursor off
murmur config set stream-keys off
murmur config set update-check off
murmur config set agent-windows off
murmur config set agent-windows on --on desk
murmur config set agent-windows as-all --on desk
murmur config set fast-sending on
```

The look and the place of the notifications, and the card with the progress of files, have their own
commands: `murmur notifications style`, `place`, `progress` and `test`.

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

On the screens, the page of a machine has "Start murmur at login", in its settings. "Settings",
"Version" leads there for this machine. It also leads to "Program for new agents" and to "History and
files".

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
