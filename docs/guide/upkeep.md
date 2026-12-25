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
1,000 clips, at most 1 GiB of history and 10 GiB of files, and everything of the last
8 days.

```
murmur storage
murmur storage keep --messages 5000
```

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
murmur plugin remove
murmur hotkeys remove
murmur leave
murmur service disable
murmur service stop
```

`leave` deletes the history, files and keys of murmur on this machine. Leave out
`hotkeys remove` if you do not use i3. Then delete the program: `~/.local/bin/murmur`,
unless you chose another folder.
