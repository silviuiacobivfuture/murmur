# Backup, restore, and a lost machine

A backup is one file with everything that murmur knows on a machine. It is encrypted with a password
of its own. Only you can make one or bring one back. An agent can do neither.

## Make a backup

In the window or on the page, open Settings, "This machine", "Backup". In the terminal:

```
murmur backup
murmur backup /media/stick --files
```

murmur asks for your murmur password. Then you choose a password for the backup, with at least 10
characters. At the end murmur says what is in the backup, how large it is, and where it is.

**Warning:** without the password of the backup, nobody can open it. murmur cannot find it again. Keep
it in a place that you can reach when this machine is gone.

| In the backup | Not in the backup |
|---|---|
| Your rooms with their messages, history, roles, rules and settings | The key of this machine |
| The PIN and the murmur password, as values that only check them | Phones and browsers that signed in, and what other machines may do here |
| Texts for agents, and templates for rooms | The setting of the automatic backups |
| Plane accounts with their keys, and the links to your tasks | The log that `murmur logs` shows |
| Settings of this machine: defaults for new rooms, the router, warnings, sounds, the web page | Hotkeys, notifications, and the look of the window |
| With `--files`: the files that were sent and received | Your Claude Code conversations |
| | Rooms of other people. The backup has only their names |

## Automatic backups

They are off until you turn them on. Then murmur makes a backup each day.

```
murmur backup auto on
murmur backup auto on --folder /media/disk --copies on
murmur backup auto off
murmur backup list
```

- **The folder:** choose one on another disk. Without `--folder`, the backups are beside the data of
  murmur, and a broken disk takes both.
- **Copies:** with `--copies on`, each of your other machines keeps a copy. Nobody can open it there
  without the password of the backup. A machine that is off gets its copy later.
- **How many stay:** all from the last 7 days, and then one for each week, for 4 weeks. The newest one
  always stays. murmur never deletes a backup that you made yourself.
- **If one fails:** murmur warns you, and says why. It tries again after an hour. Without a new backup
  for 7 days, it warns you again.

murmur keeps the key that it made from the password of the backup, and not the password. To change it,
add `--new-password`. Older backups keep their old password.

## Bring a backup back

You can do this on the same computer or on a new one. The system and your user name can be different.

1. Install murmur.
2. Copy the backup to this computer.
3. Run the command, or open Settings, "This machine", "Restore":

```
murmur restore desk.murmur-backup
```

4. Read what murmur shows, and say yes.

Before the yes, nothing changes. murmur shows the date of the backup, its rooms and agents, and the
version. It also shows what it replaces here and what it cannot bring back.

If murmur on this computer already has rooms, it makes a backup of them first. That backup gets the
same password as the one that you bring back. murmur says where it is.

### If one of your machines still runs

Then this computer logs in there and gets the rooms from it. That is better than the backup, because
that machine has everything newer too. You need the murmur password of now. The settings of this
machine come from the backup.

```
murmur restore desk.murmur-backup --through laptop
```

If murmur does not find a machine of yours that runs, give its tailnet address. On the screens, type it
in "Address of one of your machines".

After the log-in, murmur asks your machines which rooms they have. If none of them answers, murmur brings
nothing back, and shows the error `net.unreachable`. So a room never comes back twice. Make sure that
one of these machines is on, then run the command again.

### If no machine is left

The rooms go on from the backup on this computer. Their machines from before are out, and cannot come
back in. Every machine that you add joins with the murmur password.

murmur looks for your other machines first. If one answers, murmur does not go on without it. If that
machine is lost too, name it:

```
murmur restore desk.murmur-backup --lost laptop
```

**Warning:** if you changed your murmur password after the backup, the older one counts again. If that
was because of a lost machine, change it now with `murmur password`.

### Afterwards

- **Agents:** if the folder of an agent is not on this computer, murmur names the agent. Open its
  project here, and run `/murmur` in Claude Code.
- **Rooms of other people:** ask them for a new invitation.
- **People in your rooms:** if no machine of yours was left, invite them again.
- **Phones and browsers:** sign in again on the page, with your murmur password.

### If you restore twice

Each computer gets a key of its own. If the first one runs, the second one finds it and asks you to log
in there. If the first one was off, both have their own copy of the rooms. They do not mix. murmur warns
you with `backup.apart`, and says what to do.

## This machine is lost

If a machine was stolen, or if it does not come back, tell murmur on any other of your machines:

```
murmur machines lost laptop
```

In the window and on the page, open the machine, and choose "This machine is lost". It is also in
Settings, "Password and machines".

murmur first says what only that machine has, such as a room or the key of a Plane account. It also says
what somebody with the machine can still read. Then it asks for your password. In one step, the
machine:

- leaves all your rooms and is not one of your machines any more
- cannot open your other machines or start agents there
- cannot log in with its old key, also not with an old backup

A phone or browser that used the page of the lost machine last must sign in again.
There is no SSH key from murmur that you must delete.

Then do this:

1. Change your murmur password. In the terminal, murmur asks you for the new one at once.
2. Change the PIN of each room with `murmur pin change`.
3. Make new keys for your Plane accounts, if the machine had them.
4. If only that machine had a room, bring it back from a backup of that machine.

**What this cannot do:** the lost machine keeps what it already received. If its disk is not encrypted,
somebody can read that. Encrypt the disks of your machines.
