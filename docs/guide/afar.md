# Set one machine from another

You can see and change the settings of each of your machines from all the others. On most commands
you add `--on` and the name of the machine. This page lists them, and says what is safe.

## Allow it once for each machine

A machine takes changes from afar only after your yes. The room needs a PIN.

**Warning:** after this, whoever knows the PIN can change that machine from each of your machines.

```
murmur machines allow-control on --on desk
murmur machines allow-control --on desk
murmur machines allow-control off --on desk
```

- `on` asks for the PIN. The first time, it also asks for the password of the room. If you type the
  command on `desk` itself, the PIN is enough.
- Without `on` or `off`, the command only shows if the machine allows it.
- `off` ends it, and needs no PIN.

If the PIN of the room changes, this pauses. Run the first command again, and give the old PIN or
the password too.

If the machine has other rooms with a PIN, allow it in each of them within 10 minutes. On that
machine, run the command once for each room, with `--room` and its name.

## See the settings of a machine

```
murmur config --on desk
murmur hotkeys --on desk
murmur storage --on desk
murmur room list --on desk
```

The first command shows all settings in one list. To look needs the PIN, but not the yes from above.

## Change a machine

| Command | What it does on `desk` |
|---|---|
| `murmur config set notifications off --on desk` | Changes a setting, see `murmur docs upkeep` |
| `murmur hotkeys install --on desk` | Sets up or repairs the hotkeys |
| `murmur hotkeys test --on desk` | Shows which keys arrive, while somebody presses them there |
| `murmur hotkeys remove --on desk` | Takes the hotkeys out |
| `murmur storage keep --files 20GB --on desk` | Changes how much the machine keeps |
| `murmur router always --on desk` | Changes when `murmur tell` asks you |
| `murmur defaults password --on desk` | Sets the default password for new rooms |
| `murmur defaults pin --on desk` | Sets the default PIN for new rooms |
| `murmur room new shop --on desk` | Creates a room there |
| `murmur room rename shop store --on desk` | Gives a room there another name |
| `murmur join work --on desk` | Brings the machine into a room that this machine is in |
| `murmur doctor --on desk` | Looks for problems |

Nobody can see a default password or PIN again, also not from afar. If one is set already, murmur
asks for the password of the room before it replaces it.

You can bring a machine only into a room that is yours. For the room of another Human, use
`murmur invite` and `murmur accept`.

To name another room of that machine, add `--room` and its name.

## Changes that need care

murmur says first what will happen, and asks you. `--yes` answers for you.

```
murmur net use work --on desk
murmur leave --on desk
murmur doctor --fix --on desk
murmur service restart --on desk
```

- **`net use`** moves the machine to another network. The machine only tries it at first. If this
  machine does not reach it there in 2 minutes, it goes back by itself. So you cannot lose it.
- **`leave`** takes the machine out of the room and deletes the data of the room there. After that
  you do not reach it through this room.
- **`doctor --fix`** repairs only what needs no answer: hotkeys, the plugin and the background
  service. It does not change Tailscale or a firewall.
- **`service restart`** starts murmur again. The machine is back in some seconds.

## If the machine is off

murmur keeps small changes until the machine is back, for up to 7 days: `config set` and `router`. The
setting `terminal` does not wait. All other changes are refused, because they could surprise you later.

```
murmur machines waiting
murmur machines waiting --take-back 3f9c2a7b
```

The first command shows what waits. The second one forgets a change. The PIN is never on the disk.
If murmur starts again before the machine is back, run the command for the change once more.

## What works for all machines without this

- **The page:** `murmur web enable`, `murmur web disable`, `murmur web pair` and `murmur web revoke`
  work from each of your machines.
- **The PIN and the password** of a room count for all machines in it.
- **Agents:** `murmur agents allow-start on --on desk`, see `murmur docs agents`.
- **SSH:** `murmur ssh desk --allow`, see `murmur docs ssh`.
- **Names and updates:** `murmur machines rename` and `murmur update --machine`.

## Who can do this

- Only your own machines. A machine of another Human is refused.
- Agents and other programs cannot do it, because they do not know the PIN.
- The machine that changes checks the PIN itself, and never learns it.
