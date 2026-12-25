# The window, the page and your phone

They show the same things and can do the same: machines, agents, conversations, clips,
files, teams, approvals and settings.

## On a computer

```
murmur ui
```

In i3 this opens a window. On macOS, on Windows and in other Linux desktops it opens
murmur in your browser. The first time, the browser asks whether it may control
murmur.

Everything works with the keyboard. Press F1 for the list of keys.

## On a phone

The phone must be on your tailnet: install the Tailscale app, sign in with the same
user and switch it on. Then, on one machine:

```
murmur web enable
murmur web pair
```

Scan the code with the camera and confirm. murmur waits and tells you when the phone
arrives, or what keeps it away. The code works once, for five minutes. Add
the page to your home screen to open it like an app.

```
murmur web devices
murmur web revoke my-phone
murmur web disable
```

A paired phone can write to your agents and approve messages. Remove a lost one at
once with `revoke`. If the page does not open, see `murmur docs trouble`.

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
