# The page on all your machines

The page is what you open on your phone or in a browser. Each of your machines has an address
for it, and each of these addresses works. One machine serves the page for all of your rooms. The
other machines send your browser to it.

You do not have to choose that machine. If it is off, another one serves the page.

## See which machine serves the page

```
$ murmur web
http://100.64.0.1:47801/
desk serves it for 3 days. murmur picked it.

Your machines
  desk           serves the page  http://100.64.0.1:47801/
  laptop         leads there  http://100.64.0.2:47801/
```

The window and the page show the same in "Machines", with the addresses.

## Sign in on a phone or in a browser

1. Connect the device to your tailnet. See `murmur docs screens`.
2. Open one of the addresses. `murmur web phone` shows the address as a picture for the camera. On the
   screens, "Open the page on a phone" shows the same picture. If the page is off, "Turn on and show"
   starts it first.
3. Type the password of murmur. Give the device a name that you know.

The device then stays signed in on all of your machines. You do not need a code, and you install
nothing. If you do not use a device for 30 days, it must sign in again.

**What the browser shows:** the address begins with `http`, so the browser says "Not secure" next to
it. It shows no warning page. Your tailnet encrypts the connection between your devices. No other
person on the internet can open the address.

The PIN of a room stays. The page asks for it before it does something dangerous.

## When somebody signs in

Each new sign-in gives a notice on all of your machines, and on the page. It shows the name of the
device, its address and the time.

- **That was me:** the notice goes.
- **That was not me:** murmur signs the device out. Then change your password. See
  `murmur docs login`.

After 4 wrong passwords, the device must wait. The time becomes longer with each wrong password, up
to 15 minutes. All of your machines count together, so another address does not help.

## See who is signed in

```
murmur web devices
murmur web end pocket
murmur web end --all
```

`end` signs one device out on all machines. `end --all` signs out all devices.

## Move the page to another machine

```
murmur web move laptop
murmur web move --auto
murmur web never laptop
```

- `move laptop` gives the page to laptop immediately. The machine must be on. Open pages go there
  in some seconds. They keep your place and the text that you typed.
- If laptop goes off, another machine serves the page. When laptop is back for one minute, it gets
  the page again.
- `move --auto` lets murmur pick the machine again. It picks one that stays at its place, that
  reaches most other machines, and that runs for the longest time.
- `never laptop` keeps the page away from laptop. `murmur web never laptop --off` permits it again.

If you set a PIN, murmur asks for it.

## When the machine with the page is off

- **After approximately 10 seconds, another machine serves the page.** murmur writes this in its log.
- **An open page goes there by itself.** You do not have to sign in again.
- **The page stays there.** When the first machine is on again, it only shows where the page is. If
  you picked that machine with `murmur web move`, it gets the page again.
- **A page that you open later needs an address that works.** If the browser shows only its own
  error, the machine in the address is off. Open the address of another machine. Run `murmur web`
  on one of your machines, or ask an agent for the address.

Tip: save the addresses of two machines as bookmarks.

If the page says "No machine serves the page at the moment", it also says why. It looks again by
itself.

If a machine was lost or stolen, take it out with `murmur machines lost laptop`. Then it cannot serve
the page, and your devices do not go there. To remove it from one room is not enough. See
`murmur docs login`.

## Turn the page off

```
murmur web disable
murmur web enable
```

`disable` turns the page off on all of your machines. `enable` turns it on again.

## If you used murmur before 0.9

Before, one machine was the "main" one, and a phone needed a code.

- The machine that served the page continues to serve it after the update.
- Phones that you connected before stay signed in. Their address works.
- A request to move the page from before the update is closed. murmur tells you about it.
- `murmur web move` replaces `murmur main`. `murmur web end` replaces `murmur web revoke`.
- Update all of your machines: `murmur update --everywhere`. Until then, a machine with the old
  version still asks for a code.
