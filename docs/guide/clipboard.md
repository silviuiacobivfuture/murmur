# The shared clipboard

Copy on one machine and paste on another. Nothing is shared by itself: you decide each
time.

On the first machine, copy something as usual, then:

```
murmur copy
```

On the other machine:

```
murmur paste
```

Now it is on that machine's clipboard, and you paste it as usual. This works with
text, pictures, files and whole folders. A folder arrives with everything in it.

The clipboard is for you, not for your agents. It works between your own machines, in
whichever session they are, and never asks whether to accept something. Other Humans in
a session never see it, and agents can neither read it nor put anything on it: they send
files with their messages, which you allow or deny as usual.

## Collecting files

`murmur copy` replaces what you copied before. To add to it instead, copy the next files
as usual, and then:

```
murmur copy --add
```

You can go on collecting, also on different machines. One `murmur paste` gets them all.

## When a paste is interrupted

Large files take a while. If the connection breaks, a computer goes to sleep or the power
fails, murmur keeps what has arrived. As soon as the other machine is back, it asks you
whether to continue, and says how much is here already. You can also decide yourself:

```
murmur status
murmur paste --continue
murmur paste --forget
```

You get what you copied, even if the original was changed or deleted since. If the other
machine no longer has its copy, murmur says so, and you copy it again.

## With keys

`murmur hotkeys install` sets up four keys that work in every program:

- Ctrl+Alt+Shift+C: share what you copied
- Ctrl+Alt+Shift+Plus: add the files you copied to those before
- Ctrl+Alt+Shift+V: get what you copied last
- Ctrl+Alt+Shift+M: open murmur, and hide it again

On a Mac, Alt is the Option key. If something else already uses one of these keys, murmur
says so and leaves it alone. Choose others at any time:

```
murmur hotkeys install --copy Super+Shift+C --window F9
murmur hotkeys
murmur hotkeys remove
```

| System | Where the keys are kept |
|---|---|
| macOS, Windows | murmur's background service waits for them |
| Ubuntu, Pop!_OS and others with GNOME | Settings, Keyboard, Custom Shortcuts |
| COSMIC, the new Pop!_OS | Settings, Keyboard, Custom shortcuts |
| KDE, Hyprland on Wayland | your desktop asks you once to allow them |
| i3 | a file of its own beside your config |
| Others on X11, such as Xfce or Cinnamon | murmur's background service waits for them |

Some desktops offer none of these ways. Bind keys to `murmur copy --notify`,
`murmur copy --add --notify`, `murmur paste --notify` and `murmur ui --toggle` in their
own settings there.

## Without the clipboard

```
murmur clip copy "https://example.com/design/login"
murmur clip copy --file report.pdf
echo "from a script" | murmur clip copy
murmur clip
murmur clip show 3f9c2a-4
murmur clip save 3f9c2a-5 --to ~/Downloads
```

## Passwords

murmur does not share what a password manager marked as secret. `murmur copy --secret`
shares it all the same. It then stays in the history of all your machines until it is
cleaned up, so better avoid it.

## Pictures

The window and the page show PNG, JPEG, GIF and WebP pictures instead of only their names,
in messages, clips and transfers. murmur makes a small copy on your own machine for this.
Larger files than the ones that come by themselves are shown once you have saved them.
