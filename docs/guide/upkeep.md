# Updates, storage and removal

## Update

```
murmur update --check
murmur update
murmur update --everywhere
murmur update --rollback
```

Only signed releases are installed. If the new version does not start, the old one
comes back by itself. Start new Claude sessions after an update, because running ones
keep the old plugin.

`--everywhere` updates all machines of the room. A machine that is away updates when
it is back. Machines with 0.1.0 need `murmur update` typed on them once.

murmur looks once a day for a new version and asks you once, for all of your machines.
Nothing is installed before you say so, and nothing about you is sent. An agent cannot
answer, and `murmur update` does nothing inside Claude Code except `--check`. There, type
`/murmur update` yourself.

```
murmur update --later
murmur update --skip
murmur config set update-check off
```

`--later` asks again in a day, and `--skip` leaves this version out until the next one. Turning the check off counts for this machine only.

## Different versions

Machines work together only if they have the same version of murmur. As soon as two
differ, murmur asks you once for all of them, and shows every machine with its version:

```
murmur machines
murmur update --everywhere
```

Until all have the same:

- **Waits:** messages with their files, answers, questions and tasks. They say so ("waits
  until laptop has 0.4.0"), arrive in order after the update, and none is lost.
- **Is refused at once:** pasting what another version copied, starting or restarting an
  agent there, and moving a role.
- **Works:** updating, denying, removing a machine or a phone, and changing the password
  or the PIN.

A machine that is away updates when it is back. One that never comes back can be removed
with `murmur machines remove`. A machine of another Human can only be updated by them.

## Storage

murmur cleans up by itself, oldest first. It keeps 1,000 messages for each agent and
1,000 clips, at most 1 GiB of history, and everything of the last 8 days.

Files from other machines have 10 GB. Those up to 1 GB come by themselves, larger ones
when you ask for them. Both are your choice, on each machine:

```
murmur storage
murmur storage keep --messages 5000
murmur storage keep --files 50GB --largest 200MB
murmur storage keep --largest 0
```

## Faster sending (experimental)

```
murmur config set fast-sending on
murmur config set fast-sending off
```

Off by default. Files then leave this machine much faster over connections that lose
packets, such as poor Wi-Fi. It can slow down other traffic on the same connection, and
the method, called BBR, is not proven yet. Set it on the machine that sends.

## In the background

```
murmur service status
murmur service restart
murmur service disable
```

murmur starts at login. `disable` changes that.

## Remove murmur

On the machine it should leave:

```
murmur uninstall
```

It stops murmur and removes its service, its hotkeys, the Claude Code plugin and the
program. Then it asks whether to delete the data too: the history, received files,
settings and keys. If you keep them, a later install continues where this one stopped,
and the machine stays in the room. If you delete them, the machine leaves the room,
which cannot be undone.

In a script, `murmur uninstall --yes` keeps the data, and
`murmur uninstall --yes --delete-data` does not.
