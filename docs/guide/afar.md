# Set one machine from another

You can see and change the settings of each of your machines from all the others. On most commands
you add `--on` and the name of the machine. This page lists them, and says what is safe.

## Allow it once for each machine

A machine lets your other machines in only after your yes. The room needs a PIN. One yes opens three
parts:

| Part | What your other machines and your phone can do there |
|---|---|
| `control` | Change its settings, its rooms and its network, repair murmur and start it again |
| `starts` | Start new agents. A started Claude has your rights on that computer |
| `ssh` | Open a terminal, which can do all that you can do there |

**Warning:** after this, whoever knows the PIN can do all of this from each of your machines.

```
murmur machines allow
murmur machines allow on
murmur machines allow on --on desk
murmur machines allow on --on-all
murmur machines allow on --without ssh
murmur machines allow off --on desk
```

- Without `on` or `off`, the command shows what is open on each machine.
- `on` says what it opens. Then it asks where new agents can start, and for the PIN.
- For another machine, it also asks for your murmur password. You type both only once, also with
  `--on-all`.
- `--on-all` tells you the result for each machine. If one is off, murmur names it. Run the command
  again when it is back.
- `--without` leaves a part as it is.
- `off` closes all three parts, and needs no PIN.

New agents can start where your agents worked before. To allow more, use `--folder` or
`--any-folder`:

```
murmur machines allow on --folder ~/work
```

Setup asks you once about this machine. After an update, `murmur` asks you once too. If you choose
"Not now", it does not ask again. Nothing opens by itself.

If the PIN of the room changes, all three parts pause. Run the command with `on` again, and give the
password too.

If the machine has other rooms with a PIN, allow it in each of them within 10 minutes. On that
machine, run the command once for each room, with `--room` and its name.

In the window or on the page, open Machines, then a machine. In its menu at the top, choose **Allow
other machines here**. There you can leave out a part, or say yes for all of your machines at once.

When it is time to decide for a machine, the Inbox and Machines ask you there once. "Not now" ends
the question.

You can also set each part alone. On the screens, open the machine and go to "Settings". In the
terminal:

```
murmur machines allow-control on --on desk
murmur agents allow-start on --on desk
murmur ssh desk --allow
```

## See the settings of a machine

```
murmur config --on desk
murmur hotkeys --on desk
murmur storage --on desk
murmur room list --on desk
```

The first command shows all settings in one list. To look needs the PIN, but not the yes from above.

In the window or on the page, open the machine and go to "Settings".

## Change a machine

On the screens, the page of a machine has all of these. Two are not below "Settings":

- **Agents and programs** has "Move an agent" and "Add Claude sessions".
- **Rooms**, in the settings, has "Accept an invitation". At the room that you look at, the menu has
  "Invite somebody".

Rooms that this machine is not in have two limits. To move an agent into one, use `murmur agents move`.
To invite somebody into one, go to a machine that is in it.

| Command | What it does on `desk` |
|---|---|
| `murmur config set notifications off --on desk` | Changes a setting, see `murmur docs upkeep` |
| `murmur sounds volume 30 --on desk` | Changes how loud the machine plays |
| `murmur sounds test --on desk` | Plays a sound there |
| `murmur hotkeys install --on desk` | Sets up or repairs the hotkeys |
| `murmur hotkeys test --on desk` | Shows which keys arrive, while somebody presses them there |
| `murmur hotkeys remove --on desk` | Takes the hotkeys out |
| `murmur storage keep --files 20GB --on desk` | Changes how much the machine keeps |
| `murmur router always --on desk` | Changes when `murmur tell` asks you |
| `murmur router --model haiku --on desk` | Changes the model of its router |
| `murmur defaults pin --on desk` | Sets the default PIN for new rooms |
| `murmur room new shop --on desk` | Creates a room there |
| `murmur room rename shop store --on desk` | Gives a room there another name |
| `murmur join work --on desk` | Brings the machine into a room that this machine is in |
| `murmur room agents --on desk` | Shows the Claude sessions there, and adds those that you choose |
| `murmur agents move api@desk shop` | Moves an agent to another room of that machine |
| `murmur accept --on desk` | Takes an invitation of another Human there |
| `murmur plane connect --on desk` | Gives the key of Plane to that machine |
| `murmur doctor --on desk` | Looks for problems |

"Start murmur at login" is there on the screens too. If you turn it off, murmur goes on for now. After
the next start of that machine, it is away until you run `murmur service start` on it. If the system
cannot start murmur at login, you see the reason there. murmur does not stop from a screen, because no
screen could start it again.

Nobody can see a default PIN again, also not from afar. If one is set already, murmur asks for your
murmur password before it replaces it.

You can bring a machine only into a room that is yours. For the room of another Human, use
`murmur invite` and `murmur accept`.

To name another room of that machine, add `--room` and its name.

Give the key of Plane to your main machine, because that one asks Plane. The key goes there through the
encrypted connection between the two machines. It is not kept where you type it, and it is in no log.

## Changes that need care

murmur says first what will happen, and asks you. `--yes` answers for you.

```
murmur net use work --on desk
murmur leave --on desk
murmur doctor --fix --on desk
murmur service restart --on desk
murmur update --rollback --on desk
```

- **`net use`** moves the machine to another network. The machine only tries it at first. If this
  machine does not reach it there in 2 minutes, it goes back by itself. So you cannot lose it.
- **`leave`** takes the machine out of the room and deletes the data of the room there. After that
  you do not reach it through this room.
- **`doctor --fix`** repairs only what needs no answer: hotkeys, the plugin and the background
  service. It does not change Tailscale or a firewall.
- **`service restart`** starts murmur again. The machine is back in some seconds.
- **`update --rollback`** goes back to the version before the last update. Until your machines have
  the same version, messages wait. `murmur update --machine desk` updates it again.

## If the machine is off

murmur keeps small changes until the machine is back, for up to 7 days: `config set`, `router` and
`agents move`. The setting `terminal` does not wait. All other changes are refused, because they could
surprise you later.

```
murmur machines waiting
murmur machines waiting --take-back 3f9c2a7b
```

The first command shows what waits. The second one forgets a change. The settings of the machine
show what waits too, and Rooms shows the agents that wait to move. Both have "Take back". The PIN is
never on the disk. murmur forgets it after 24 hours, and when it starts again. If the machine is not
back before that, run the command for the change once more.

## What works for all machines without this

- **The page:** `murmur web enable`, `murmur web disable`, `murmur web pair` and `murmur web revoke`
  work from each of your machines.
- **The PIN** of a room counts for all machines in it, and **your password** for all your machines.
- **Names and updates:** `murmur machines rename` and `murmur update --machine`.

## What needs somebody at the machine

- The first installation, and the first setup.
- To switch a machine on.
- To log in to Tailscale or to Claude.
- Questions of the system itself, such as the firewall of a Mac.

## Who can do this

- Only your own machines. A machine of another Human is refused.
- Agents and other programs cannot do it, because they do not know the PIN.
- The machine that changes checks the PIN itself, and never learns it.
