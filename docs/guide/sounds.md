# Sounds

murmur makes a sound when an agent needs you. **It plays on one machine: the one that you used
last.** It does not matter how long ago that was.

Your phone and each page count as machines here. So if you look at murmur on your phone, the phone
plays.

```
murmur sounds
```

This shows if sounds are on, which machine plays the next one, and why.

## If the machine cannot play

murmur skips a machine that is off, asleep or muted, or that has no speakers. Then the next machine
plays. You never hear one thing twice.

- Two machines that cannot reach each other both think that they are alone. Then each of them can
  play.
- A machine that wakes up plays at most one quiet sound for all that came before.
- A program that starts plays nothing for what was there already.

Each machine must have your murmur password, and the same version of murmur. A machine with an older
version makes no sounds.

## What makes a sound

| Group | When | At first |
|---|---|---|
| `needs` | A message needs your yes, or an agent has a question, a permission, a change or a task for you | `call` |
| `people` | The same from another person in your rooms, what a person shares with you, and a change of access | `call` |
| `trouble` | An agent or a task stopped with an error, a room has no lead and murmur needs you, or a file failed | `problem` |
| `answers` | An agent answered your message | `message` |
| `machines` | One of your machines went offline or needs care | `soft` |
| `done` | An agent ended its turn, or a task is finished | off |
| `files` | A file or a paste arrived, or there is a new version of murmur | off |

At first, a call is only for what waits for you. The rest is calm, or off, because it can happen all
day.

It does not matter which room you see. An agent in another room makes the same sound.

If many things happen together, you hear one sound. A dialog of Claude Code makes a sound after 10
seconds, because you can be in front of it.

Each group has several types, and each type has its own sound. `murmur notifications` shows all types
with their names. Choose another sound for a type or for a whole group, or none:

```
murmur sounds set done done
murmur sounds set answers soft
murmur sounds set machines off
murmur sounds set too_hot problem
```

If you set a group, all of its types get the same sound. In Settings, the bell beside a sound plays it.
So you hear what you chose.

The sounds are `call`, `message`, `done`, `problem` and `soft`.

## Quiet times

```
murmur sounds pause 1h
murmur sounds pause tomorrow
murmur sounds pause off
murmur sounds quiet 22:00-07:00
murmur sounds quiet off
murmur sounds off
murmur sounds on
```

- `pause tomorrow` ends at 8:00. A pause is at most 7 days.
- On the screens, "Other" and "Other times" open a field for each time that the choices do not have,
  such as 22:15-07:00.
- `quiet` uses the clock of the machine that would play.
- `murmur sounds in-front off` makes no sound while you look at murmur.

murmur does not play these sounds later.

## Choose the machine

```
murmur sounds machine desk
murmur sounds machine auto
```

The first command always uses `desk`. If `desk` is off or muted, another machine plays. `auto` goes
back to the machine that you used last.

## Volume

```
murmur sounds volume 30
murmur sounds test
murmur sounds volume 30 --on desk
murmur sounds test --on desk
```

The volume is for one machine. On the screens, "Other" takes each number from 0 to 100. With volume 0, the machine is skipped. All other settings are the
same on all your machines. murmur uses the speakers that your system uses.

`--on` changes another machine. It needs your yes for that machine, see `murmur docs afar`.

## In the window and on the page

Open "Settings", then the tab "Notifications". You see the same settings there. "Play" plays one sound on
the machine beside it. The palette has "Pause sounds", for one hour.

The page has its own volume. **A browser plays nothing before you touch the page once.** The page
must also be in front. A phone with a dark screen cannot play.

## How murmur knows where you are

| System | What murmur uses |
|---|---|
| Linux with X11 | The last key or mouse movement |
| Linux with GNOME on Wayland | The same |
| Linux with another desktop on Wayland | Only murmur's own window, because the system does not say more |
| macOS, Windows | The last key or mouse movement |

murmur asks only when a sound is due. It never sees what you type. Your machines tell each other
only how long ago you used them.

## What plays the sounds

| System | Program |
|---|---|
| Linux | `pw-play`, `paplay`, `aplay` or `play`, the first that is there |
| macOS | `afplay` |
| Windows | PowerShell |

`murmur doctor` says if one is missing. To keep a computer silent, set `MURMUR_SILENT=1` in the
environment of murmur.

Agents cannot play a sound, and cannot change these settings.
