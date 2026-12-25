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
   `murmur net` says whether they are on the session's net.
2. Run `murmur doctor` on both.
3. Setup finds only machines of the same Tailscale user. For another one, give its
   address: `murmur join --through <address>`.
4. On a Mac, its own firewall can block murmur although Tailscale works.
   `murmur doctor --fix` lets murmur through, and nothing else. It may be needed again
   after an update.

## Tailscale is missing or not logged in

Run `murmur setup`, or `murmur doctor --fix` if the machine is in a session already.
Both offer to install Tailscale and to log in.

- The private server does not answer: open its address in a browser on this machine. A
  warning there means that its certificate is wrong.
- The login page shows a command: the person who runs the Headscale server must enter
  it there.
- "Tailscale does not allow this account to do that": on Linux, only root and one
  account, its operator, may change networks. `sudo tailscale set --operator=$USER`
  makes you the operator of the network in use. Programs that run as you, agents
  included, can then change Tailscale too.
- macOS shows no connection after the installation: open the Tailscale app, and allow
  its system extension and VPN configuration.
- `tailnet.unreadable` on a Mac: murmur up to 0.1.4 could not use the Tailscale app from
  the background. Run `murmur update`.

## The page does not open on my phone

```
murmur web
```

It says whether the page is on, whether your phone is online in your tailnet, and
whether it ever reached the page, with what to do in each case. If the phone is online
and still cannot reach it, switch Tailscale off and on again, first on the phone, then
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
