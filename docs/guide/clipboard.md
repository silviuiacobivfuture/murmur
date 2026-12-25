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
text, pictures and files.

## With keys

In i3, `murmur hotkeys install` sets up three keys, without the keys you already use:

- Ctrl+Alt+Shift+C: share what you copied
- Ctrl+Alt+Shift+V: get the newest shared clip
- Ctrl+Alt+Shift+M: open murmur, with every earlier clip

Elsewhere, bind keys to `murmur copy` and `murmur paste` in the settings of your
system.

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
