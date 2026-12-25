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

`--everywhere` updates all machines of the session. A machine that is away updates when
it is back. Machines with 0.1.0 need `murmur update` typed on them once.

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
and the machine stays in the session. If you delete them, the machine leaves the session,
which cannot be undone.

In a script, `murmur uninstall --yes` keeps the data, and
`murmur uninstall --yes --delete-data` does not.
