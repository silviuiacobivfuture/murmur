# The window, the page and your phone

They show the same things and can do the same: machines, agents, conversations, clips,
files, teams, approvals and settings.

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

Whenever you open murmur again, it shows what you left: the same session, page and
conversation, with what you had not sent yet. The page in the browser remembers this too,
except for unsent messages.

Everything works with the keyboard. Press F1 for the list of keys.

## Several agents side by side

In the page, choose the layout `herdr` under Settings, or open `/herdr`. It looks and works
like the terminal program of that name: sessions and agents at the left, tabs, and panes that
each show what one agent does. Press Ctrl+B and then `?` for all keys, or use the menus. There
are no terminals in it, and closing a pane never ends an agent. The browser remembers how you
arranged it.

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

The first machine of a session serves the page by itself. If it is off for two minutes,
another one takes over. The phone finds that one and is let in without a new code. This
also works when you open the page while its machine is off, as long as the browser still
has it. If the browser only shows its own error, open the address of another machine. The
settings list them under "If this machine is off". Put one of them on your home screen
next to the first.

```
murmur web devices
murmur web revoke my-phone
murmur web disable
```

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
