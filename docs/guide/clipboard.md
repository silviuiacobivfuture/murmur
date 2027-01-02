# The shared clipboard

Copy something on one machine, and paste it on another one. Use this when you need a text, a
picture, a file or a folder on another of your machines. murmur shares nothing by itself. You
decide each time.

1. On the first machine, copy something with Ctrl+C (Cmd+C on a Mac).
2. Share it:

```
murmur copy
```

3. On the other machine, get it:

```
murmur paste
```

4. Press Ctrl+V there (Cmd+V on a Mac). For files, do it in a folder of the file manager.

A phone has no keys for this. On the page or in the window, open Clipboard and press "Share a text".

This works with text, pictures, files and full folders. A folder arrives with all its contents.

The clipboard is for you, not for your agents. It works between your own machines, in all of your
rooms, and never asks you to accept something. Other Humans in a room never see it. Agents cannot
read it or put anything on it. Agents send files with their messages, and you allow or deny those
as usual.

## Collect several things

`murmur copy` replaces what you copied before. To add to it instead, mark or copy the next text,
file or picture. Then press the key that adds, or run:

```
murmur copy --add
```

You can do this many times, also on different machines. The notification says what you have now, for
example "3 texts and 2 files". One paste gives all of it:

- **Texts** come in the order in which you copied them, with an empty line between them.
- **Texts and files** come one after the other. murmur presses the keys for paste two times, because
  most programs take only one of the two. If you go to another window, murmur does not paste the
  files there.
- **In a terminal** you get the texts. The notification offers to save the files.
- **In a file manager** you get the files. Press the keys in a text field to get the texts.
- **Firefox on Linux** takes only one file from each paste. murmur pastes up to 20 files there, one
  after the other. If there are more, the notification offers to save them.
- **If murmur cannot press keys,** your own keys give the files in a browser or a file manager, and
  the texts in most other programs. On macOS and Windows they always give the texts. `murmur paste
  --save` saves the files.

A normal copy starts again. To see what you collected, open Clipboard in the window or on the page.
There you can remove one part, or press "Clear". In a terminal:

```
murmur clip show
murmur clip remove 2
murmur clip clear
```

murmur does not add a password that a password manager marked. `murmur copy --add --secret` adds it.

## Save files in a folder from a terminal

A terminal takes no files from the clipboard. Go to the folder where you want them, then run:

```
murmur paste --here
```

murmur saves the files there. It never replaces a file. If a name is taken, the new file gets a
number, such as `plan (1).txt`.

## When a paste stops before its end

Large files need some time. If the connection breaks, or if a computer goes to sleep or loses
power, murmur keeps what arrived. When the other machine is back, murmur asks you if it must
continue. It also tells you how much is here already. You can also decide yourself:

```
murmur status
murmur paste --continue
murmur paste --forget
```

`--continue` gets the rest. `--forget` gives up that paste.

You get what you copied, also if somebody changed or deleted the original after that. If the other
machine does not have its copy any more, murmur tells you. Then copy it again.

## Use keys

`murmur hotkeys install` sets up four keys that work in all programs:

| Keys | What they do |
|---|---|
| Ctrl+Alt+Super+C | Share what you marked or copied |
| Ctrl+Alt+Super+Plus | Add what you marked or copied to what you copied before |
| Ctrl+Alt+Super+V | Get what you copied last, and paste it |
| Ctrl+Alt+Super+M | Open murmur, or hide it again |

These are the usual keys. **Your machine can have other keys: run `murmur hotkeys`.** Each machine
has its own, so run it on both. If yours are not the usual keys, it also shows the command that
sets those.

On Windows, Super is the key with the Windows sign. On a Mac, Super is the Command key, and Alt is
the Option key. If another program already uses one of these keys, murmur tells
you and does not change that key. You can choose other keys at any time, with `--copy`, `--add`,
`--paste` and `--window`:

```
murmur hotkeys install --copy Super+Shift+C --paste Super+Shift+V --window F9
murmur hotkeys install --dry-run
murmur hotkeys
murmur hotkeys test
murmur hotkeys remove
```

In murmur, open the page of the machine, or "This machine" in Settings. Press "Change" beside
"Hotkeys" and write the keys.

### One press copies, one press pastes

| System | Copy | Paste |
|---|---|---|
| Linux with X11, such as i3 and Pop!_OS 22.04 | Takes what you marked or copied last | Pastes where the cursor is |
| macOS, after you allow it | Copies what you marked | Pastes where the cursor is |
| Windows | Copies what you marked | Pastes where the cursor is |
| sway and other desktops with the protocols of wlroots | Takes what you marked or copied last | Pastes where the cursor is |
| GNOME, KDE and COSMIC with Wayland | Press Ctrl+C first | Press Ctrl+V after it |

- **Nothing is marked.** murmur shares what you copied before. The notification says "Shared again",
  and when you copied it.
- **A terminal.** murmur never presses Ctrl+C there, because that stops programs. It uses the other
  keys of the terminal.
- **Files in a program that takes only text,** such as a terminal or a text editor. murmur presses
  nothing, because you would get only a name. The notification says so. Press "Save it" to put the
  files in Downloads, or "Save and show" to see them there too. In a terminal, `murmur paste --here`
  saves them in its folder, and `murmur paste --save` in Downloads.
- **A terminal inside another program, such as VS Code.** murmur sees only VS Code and presses
  Ctrl+V. On Linux, that terminal does not paste then. Press Ctrl+Shift+V there. In the editor of VS
  Code, one press is enough.
- **A program that murmur does not know.** murmur presses the keys. Some programs then paste the address of the
  file, such as `file:///…/plan.txt`, and others paste nothing. Paste the files in a file manager,
  or where the program takes attachments.
- **Another program replaces the clipboard.** This can be a screenshot tool, between the
  notification and your Ctrl+V. Then Ctrl+V pastes the screenshot. Nothing is lost: press the key
  for paste again. If you copied the screenshot on purpose, it stays on your clipboard.
- **Another window.** If you go to another window before the files are here, murmur presses nothing.
  Press Ctrl+V in the folder (Cmd+V on a Mac).
- **A window of an administrator on Windows.** Windows lets murmur press no keys there.
  Press Ctrl+V.

On Wayland, marked text counts only if the background service saw you mark it after the last copy.

murmur waits until you release the keys. If you hold them for more than 3 seconds, it presses
nothing.

If nothing is left to do, the notification says "Pasted". If a step is left for you, it begins with
that step, such as "Now press Ctrl+V in the folder: 1 file from laptop".

**On a Mac,** macOS asks you once if murmur may press keys. Open System Settings, Privacy & Security,
Accessibility, and switch murmur on. If it stops after an update, switch murmur off and on again.
`murmur doctor` tells you if this is missing.

If you want to paste by yourself, switch off "Paste where the cursor is". It is beside the hotkeys
in Settings, and on the page of the machine. Or run:

```
murmur config set paste-at-cursor off
```

### Your own clipboard stays as it is

The keys of murmur do not change what you copied with Ctrl+C. After them, Ctrl+V pastes the same as
before. This works with X11, sway, macOS and Windows. murmur keeps what is on your clipboard, in all its formats, and puts it
back. It does this only in memory, and sends it to no other machine.

Your clipboard has the new contents in these cases, and the notification says so:

- **You still have to paste.** murmur could press no key, or the program takes no files.
- **The program did not ask for the contents** in 3 seconds.
- **The program shows another computer,** such as Remmina or a virtual machine. It can read the
  clipboard much later.
- **Your clipboard holds too much.** murmur keeps up to 64 MB, and waits for it up to 2 seconds.

If you or a program copy something at that moment, that stays. A password that a password manager
marked stays on the clipboard for 10 more seconds, and then murmur removes it.

X11 and sway tell murmur when a program reads the clipboard. macOS and Windows do not. There, murmur
puts the old contents back 1.5 seconds after the key, and 6 seconds after it in a file manager. So a slow program can paste the old contents. Then
switch off "Paste where the cursor is", and press Ctrl+V yourself.

On GNOME, KDE and COSMIC with Wayland, murmur can press no keys. So the new contents stay on your
clipboard until you paste them.

`murmur paste` in a terminal always puts the contents on your clipboard, because you paste them by
yourself after it.

### Options and places

- `--dry-run` shows what would change, and changes nothing.
- `murmur hotkeys` shows your keys.
- `test` shows which keys reach murmur. It copies and pastes nothing. It waits 30 seconds, or as long
  as you say: `--seconds 60`.
- `remove` takes out all that murmur set up.

| System | Where the keys are kept |
|---|---|
| macOS, Windows | murmur's background service waits for them |
| Ubuntu, Pop!_OS and others with GNOME | Settings, Keyboard, Custom Shortcuts |
| COSMIC, the new Pop!_OS | Settings, Keyboard, Custom shortcuts |
| KDE, Hyprland on Wayland | your desktop asks you once to allow them |
| i3 | a file of its own beside your config |
| Others on X11, such as Xfce or Cinnamon | murmur's background service waits for them |

Some desktops have none of these ways. There, open the settings of the desktop and set a key for
each of these commands: `murmur copy --notify`, `murmur copy --add --notify`,
`murmur paste --notify` and `murmur ui --toggle --notify`.

### Keys of other programs

In older versions, the usual keys had Ctrl+Alt+Shift or Super+Alt+Shift. An update changes them to the
new ones, and tells you once. Keys that you chose yourself stay. If another program uses one of the new
keys, all four old keys stay on that machine. The notification names the key and that program.

murmur looks for other users of its keys, as far as it can:

| System | What to know |
|---|---|
| i3, GNOME, COSMIC | murmur reads the settings of the desktop, and names what uses a key. |
| sway, KDE | Their usual settings that we read use none of these keys. |
| Hyprland | Not checked. |
| Windows | Windows itself uses none of these keys. PowerToys uses Ctrl+Alt+Super+V in its part "Advanced Paste". |
| macOS | macOS itself uses none of these keys. VoiceOver uses Ctrl+Option for its own keys. We did not check if it has the same ones. |

If PowerToys has the key, `murmur doctor` tells you. Clear the key for "Paste as plain text directly"
in PowerToys. Or choose another key: `murmur hotkeys install --paste <keys>`.

### Moonlight and Sunshine

When Moonlight shows another computer, the keys of murmur work on that computer. You do not have to
change anything in Moonlight. For example:

1. In the stream, mark a file on desk and press Ctrl+Alt+Super+C.
2. Go to another window on laptop, and press Ctrl+Alt+Super+V.

Your desktop gives the key to murmur on the computer in front of you. murmur sees that Moonlight is in
front, and asks the other computer to do it. The notification says what happened there, such as "Copied
on desk: 1 file". The clipboard of the computer in front of you stays as it is.

This works if:

- both computers are machines of yours, in the same room, and both are online
- both have this version of murmur
- you started the stream with the address or the murmur name of that machine, or Sunshine shows the
  machine by its murmur name
- Sunshine uses its usual port; murmur sees no stream on another one

If not, murmur does nothing on both computers, and the notification says why. Then set "Capture system
keyboard shortcuts" to "always" in Moonlight, and press the key again. Moonlight then sends all keys to
the other computer. Its choice "in fullscreen" counts only if Moonlight itself fills the screen, and
not if your window manager does that.

An agent and a machine of another person cannot use this. To switch it off on a machine, for the keys
that go out and those that come in, run `murmur config set stream-keys off`. In the window and on the
page, it is "Keys in a stream" in the settings of the machine.

Moonlight has its own actions for Ctrl+Alt+Shift and some letters. Its V types the clipboard of the
computer in front of you as text. Of a file, it types only the path. So do not choose these keys for
murmur.

murmur tells you about the stream here:

- in the notification after a copy, once, on a computer with Moonlight
- above the list in Clipboard, in `murmur hotkeys` and in `murmur doctor`
- on the computer that you stream, when another machine copies something: "New from laptop:
  plan.txt. Paste it on this computer with Ctrl+Alt+Super+V."

After each key, a notification says what happened. It names the files, such as "Shared: plan.txt and
2 more". Of a text it shows only how long it is, such as "Shared: text, 24 characters". A paste also says from which machine it is and how old, such as "1 file from
laptop, 5 minutes ago". If a key fails, the notification says why and what to
do. `murmur config set notifications off` hides the notifications, but not the errors.

## Copy and paste do nothing

Do these steps on both machines, because each one has its own keys:

1. See the keys of this machine: run `murmur hotkeys`.
2. Test the keys: run `murmur hotkeys test`, then press each key. If a key does not arrive, the
   test shows the likely causes, with a step for each.
3. Copy something as usual. Then run `murmur copy` in a terminal on the first machine, and
   `murmur paste` on the other one. If one fails, it says why.
4. Run `murmur doctor`. It checks the keys, the background service and the connection. `murmur fix`
   repairs what it can.
5. No notification came? Run `murmur logs`. Each copy and paste says there how murmur told you. If
   your system shows no notification, murmur uses a box of its own. The Inbox of your other machines
   then says that this machine cannot show notifications.

If the keys fail and the commands work, the problem is only in the keys. If the commands fail too,
the keys are not the cause.

## Share without the clipboard

A *clip* is one thing that you shared. `murmur clip` shares a text or a file directly, for example
from a script, and shows what you shared before:

```
murmur clip copy "https://example.com/design/login"
murmur clip copy --file report.pdf
echo "from a script" | murmur clip copy
murmur clip
murmur clip list --limit 50
murmur clip show 3f9c2a-4
murmur clip save 3f9c2a-5 --to ~/Downloads
```

- `murmur clip` and `murmur clip list` show the last 20 clips. `--limit` changes this number. If you
  shared the same thing several times after each other, it is one line with the last time. With
  `--json`, you get each of them.
- `show` shows one clip. Without an ID, it shows the parts of what you copied last, with numbers.
- `remove` takes the part with this number out of what you copied last. `clear` takes out all.
- `save` saves the files of a clip. It never replaces a file that exists.

## See all files

`murmur files` shows the files that came with clips and with messages. The list shows 20 files if
you do not give a `--limit`:

```
murmur files list --limit 50
```

`murmur docs messages` tells you more about files in messages.

## Passwords

murmur does not share what a password manager marked as secret. `murmur copy --secret` shares it
anyway. **Avoid this,** because the secret then stays in the history of all of your machines until
murmur removes old entries.

## Pictures

The window and the page show PNG, JPEG, GIF and WebP pictures, not only their names. You see them
in messages, clips and transfers. For this, murmur makes a small copy on your own machine. Some
files are too large to come by themselves. You see such a picture after you save the file.
