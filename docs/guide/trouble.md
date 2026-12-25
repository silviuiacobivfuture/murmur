# When something does not work

Start with this. It checks everything and names one fix for each problem:

```
murmur doctor
murmur doctor --fix
```

Every error has a code, and `murmur explain` tells you more about it:

```
$ murmur explain tailnet.shields_up
tailnet.shields_up
Tailscale's "shields up" setting blocks all incoming connections, so other
machines cannot reach murmur here.

What to do:
  1. Run `tailscale set --shields-up=false`, or `murmur doctor --fix`.
```

## The machines do not see each other

1. Run `tailscale status` on both. Both must be listed and online.
2. Run `murmur doctor` on both.
3. Setup finds only machines of the same Tailscale user. For another one, give its
   address: `murmur join --through <address>`.

## The page does not open on my phone

1. Is Tailscale switched on in the phone's app, with the same user?
2. Is the page on? Run `murmur web status`.
3. Is the phone online? Run `tailscale status` on the machine that has the page.
4. Can that machine reach it? Run `tailscale ping` with the phone's name.
5. If only the ping fails, switch Tailscale off and on again, first on the phone, then
   on the machine.

## An agent does not react

1. Does `murmur agents` list it? If not, type `/murmur` in that Claude session.
2. Does `murmur approvals` show a message that waits for you?
3. Is its policy `inbox`? Then it reads messages on its next turn only.
4. Was murmur updated while it ran? Start a new Claude session.

## I see no notifications

Run `murmur config` to see whether they are off, then `murmur doctor`. Requests always
wait in `murmur approvals` too.

## Report a problem

Open an issue at https://github.com/silviuiacobivfuture/murmur/issues with the error,
what you did, and the output of `murmur doctor`. Remove names and addresses that you
do not want to publish.
