# The window, the page and your phone

They show the same things and can do the same: machines, agents, conversations, clips,
files, tasks, rooms, approvals and settings.

## On a computer

```
murmur ui
```

This opens murmur's window, on macOS, Windows and Linux. Ctrl+Alt+Shift+M does the same from
any program, and hides it again. On a Mac, Alt is the Option key. If the key does nothing, run
`murmur hotkeys install`.

Escape closes the window too, and you are back in the program you came from. In a text field,
the first Escape leaves the field and the second one closes the window. It stays open while
you work in another program, so that you can copy between them.

On a Mac it floats in the middle of the screen with the pointer. It has no title bar: move it
at its top, resize it at its edges, and close it with the cross. It is not in the Dock nor
in Cmd+Tab, so if other windows cover it, press the shortcut. On Windows and Linux it opens at
the right edge. You can choose, here or under Settings:

```
murmur ui --at middle
murmur ui --at edge
```

In i3 it always floats, and i3 decides where. Some desktops on Wayland choose the place of
windows themselves. Round corners and the shadow need a desktop that can show transparent
windows, and on Windows the round corners need Windows 11.

If you prefer your browser, or the window cannot open:

```
murmur ui --page
```

The first time, the browser asks whether it may control murmur.

Whenever you open murmur again, it shows what you left: the same room, page and
conversation, with what you had not sent yet. The page in the browser remembers this too,
except for unsent messages.

## Without the mouse

Everything works with the keyboard, with the same keys in the window and the page. Press F1
or `?` for those that do something at the place where you are.

Single letters work while you are not typing. Escape leaves a field:

| Key | What it does |
|---|---|
| `j` `k`, or the arrows | next and previous in a list, card or message |
| Enter | open what is marked. On a card that waits: go to its field |
| `a` `d` | allow or deny the marked message |
| `1` to `5`, or Ctrl+1 to 5 | open a view |
| `o` | go to what waits for you |
| `w` | write to the open agent |
| `r` | reply to the marked message, or to the last one |
| `v` | change between an agent's work and its messages |
| `/` | search here. Ctrl+K finds a view, agent or @group from anywhere |
| `n`, or Alt+N | new message, to somebody you choose or that [murmur finds](messages.md) |
| `s` | choose a room, or open yours if there is only one |
| Escape | back. In the window, when there is nothing to go back to: close it |

`a` and `d` only answer the message that has the frame around it and that you can see. If
none has, `a` marks the first one and answers nothing. Just after a list has changed, or
while the key is held down, they do nothing. A command is never answered by a letter: the
key goes to the button, and Enter presses it.

If you do not want single letters, for example because you use speech input, turn them off
under Settings, "This window" or "This page". The keys with Ctrl and Alt stay.

## How the window and the page are arranged

The views are at the left, or at the bottom on a phone and in a narrow window. What waits for you is on Home, with
the agents that work now beside it. In all other views a bar above the content says what
waits. On a wide screen or window everything stays inside one frame in the middle, so that lines do
not get too long. Messages show their Reply button when the pointer is over them.

## One agent

Open an agent to see three parts:

- **Work:** what it is doing right now.
- **With others:** its messages.
- **About:** its roles, project and task, since when it works, its machine and folder, and who
  reaches it without asking you, with the reason. You change roles, project and that setting
  here.

Home also shows under "Needs a look" what does not go on: tasks that are stuck, machines that
are off or have an old murmur, and a room that lacks a lead or a worker.

## Tasks

Tasks are off until you connect Plane, a program for projects that you or your company runs.
Open Settings, "Tasks and Plane", and press "Connect Plane". Five steps lead you through it, with
buttons that open the right page of your Plane:

1. Choose between an account of its own for murmur and yours. One of its own is better: you see
   in Plane what your agents did, and its key opens only the projects you choose.
2. Paste the address of any page of your projects.
3. Make the account, and add it only to the projects for your agents. If you sign in to Plane with
   Gitea, GitHub, Google or a company login, murmur needs a user there first.
4. Make a key with that account, and paste it. It is never shown again, and the page says on
   which machines it is kept.
5. Look at what was found, and connect. murmur warns you if the key is that of your own
   account, or if it also opens projects that agents do not need.

Nothing is sent before the fourth step. Then open the room, turn on "Work on tasks", and open each
agent to choose its project under "About".

"Tasks" is beside "Agents". What needs you is first, then what does not go on. Open a task to see
what it says, who works on it and on which machine, what happened, and what you can do now. Tasks
that only you can let go on are on Home as well: those that somebody else wrote in Plane, and
those that you want to finish yourself.

To stop, open Plane in the settings and press "Disconnect". The key is deleted, and all tasks stay
in Plane as they are.

## Different versions, and new ones

If your machines have different versions of murmur, Home shows all of them, first and in a colour
of its own. "Update all" brings yours to the newest one. A machine that is off does it when it is
back. If one could not, it says why and what to do, and "Try again" is beside it. A machine of
somebody else can only be updated by them: "Ask Ann to update" copies a message for them.
"Not now" leaves a line on Home. Messages that wait because of this say until when.

When there is a new version, Home shows what is new. Install it everywhere, be asked again
tomorrow with "Later", or skip this version. Under Settings, "New versions", you can turn this
off or look at once.

## Several agents side by side

In the page or in the window, choose the layout `herdr` under Settings, or type "layout" in
the search with Ctrl+K. In the page, `/herdr` opens it as well. It looks and works like the
terminal program of that name: rooms and agents at the left, tabs, and panes that each show
what one agent does. Press Ctrl+B and then `?` for all keys, or use the menus. There are no
terminals in it, and closing a pane never ends an agent. The browser and the window each
remember how you arranged it. To go back, press Ctrl+B and then `q`, or choose
"detach: back to murmur" in the menu.

## On a phone

The phone must be on your tailnet: install the Tailscale app, sign in with the same
user and switch it on. Then, on the machine that serves the page, or on any machine if
you have a PIN:

```
murmur web pair
```

Scan the code with the camera and confirm. murmur waits and tells you when the phone
arrives, or what keeps it away. The code works once, for five minutes. Add
the page to your home screen to open it like an app.

One of your machines, the main one, serves the page for all of your rooms. If it is off
for two minutes, another one takes over: see `murmur docs main`. The phone finds that one and is let in without a new code. This
also works when you open the page while its machine is off, as long as the browser still
has it. If the browser only shows its own error, open the address of another machine. The
settings list them under "If this machine is off". Put one of them on your home screen
next to the first.

```
murmur web devices
murmur web revoke my-phone
murmur web disable
```

`disable` turns the page off on all of your machines.

A paired phone can write to your agents and approve messages. Remove a lost one at
once with `revoke`. If the page does not open, see `murmur docs trouble`.
The settings show through which machine a phone was let in. It has to be paired again if
you remove that machine.

## Notifications

Each machine has its own setting:

```
murmur config set notifications simple
```

- `simple`: says who wants what. A click opens murmur. This is the default.
- `buttons`: you can allow and deny in the notification itself.
- `off`: none. Requests wait in murmur.

In i3 a small badge beside the pointer shows clips and files that come and go. Turn it
off with `murmur config set cursor off`.
