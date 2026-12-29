# When something does not work

Open a terminal on the computer that has the problem, type this and press Enter:

```
murmur fix
```

It checks everything and repairs what it can. It asks before each change; read the
question and type `y`. At the end it lists what is left, on which computer, and what to
type there. Run it again after that, until it says "Everything works."

- To open a terminal on a Mac: press Cmd+Space, type `terminal`, press Enter.
- On Windows: press the Windows key, type `powershell`, press Enter.
- On Linux: open the program called Terminal or Console.
- "command not found": close the terminal and open a new one. If that does not help,
  install murmur again. This keeps your rooms and settings.

`murmur doctor` only looks, and shows every check.

Every error has a code, and `murmur explain` tells you more about it:

```
$ murmur explain tailnet.shields_up
tailnet.shields_up
Tailscale's "shields up" setting blocks all incoming connections, so other
machines cannot reach murmur here.

What to do:
  1. Run `tailscale set --shields-up=false`, or `murmur doctor --fix`.
```

## There are no agents, or Claude does not know /murmur

A machine shows no agent until you type /murmur in a Claude Code session on it.

1. On that machine, run `murmur fix`. It adds murmur to Claude Code if needed.
2. Close Claude Code and start it again with `claude`.
3. Type /murmur in it. The agent now appears in `murmur status` and in the window.

## The machines do not see each other

1. Run `tailscale status` on both. Both must be listed and online.
   `murmur net` says whether they are on the room's net.
2. Run `murmur fix` on both.
3. Setup finds only machines of the same Tailscale user. For another one, give its
   address: `murmur join --through <address>`.
4. On a Mac, its own firewall can block murmur although Tailscale works.
   `murmur fix` lets murmur through, and nothing else. It may be needed again
   after an update.

## Each computer has its own room

This happens when setup created a room on both. `murmur fix` notices it when a
computer is alone in its room. Keep one room, here called `home`. On the computer
that is not in it:

1. Run `murmur join home` and type the password of `home`.
2. If you do not need the other room, here `spare`, any more, run
   `murmur --room spare leave`. This deletes its history on this computer.

## Tailscale is missing or not logged in

Run `murmur setup`, or `murmur fix` if the machine is in a room already.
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

## A message waits until a machine has another version

The machines run different versions of murmur. `murmur machines` shows which one has
what, and `murmur update --everywhere` updates all of yours. If that does not end it:

- **A machine is away:** it updates when it is back. If it never will be, remove it:
  `murmur machines remove <machine>`.
- **An update failed:** `murmur machines` says why. The old version goes on running
  there. Run `murmur update` on it by hand.
- **You went back to an older version on one machine:** go back on the others as well,
  with `murmur update --version <version>` on each, or update that one again.
- **"was never released":** one machine runs a version that you built yourself. Install
  the same one on the others, or a released one on that machine.
- **The machine belongs to somebody else:** ask them to run `murmur update`.

What waits is kept all the time, also when murmur restarts.

## The page does not open on my phone

```
murmur web
```

It says whether the page is on, whether your phone is online in your tailnet, and
whether it ever reached the page, with what to do in each case. If the phone is online
and still cannot reach it:

1. Switch Tailscale off and on again, first on the phone, then on the machine.
2. Log out of Tailscale on the phone and in again, with the same user and server. An old
   login can look connected and reach nothing.
3. Let the phone through the machine's firewall. `murmur web` says which port.

If the machine that served it is off, wait 2 minutes until another one stands in. Then
`murmur main` says on any machine which one it is, and its address.

## A request to move the main machine does nothing

1. Run `murmur requests`. It says which machine still waits for your answer.
2. Accept it there too, or once on the page or your phone.
3. If the old main machine is off, only an answer on the page counts.
4. After 10 minutes it is over. Ask again with `murmur main <machine>`.

## An agent does not react

1. Does `murmur agents` list it? If not, type `/murmur` in that Claude session.
2. Does `murmur approvals` show a message that waits for you?
3. Is its policy `inbox`? Then it reads messages on its next turn only.
4. Is it `offline`? Then its Claude is closed. Open the same Claude session again.
5. Was murmur updated while it ran? Start a new Claude session.

## I see no notifications

Run `murmur config` to see whether they are off, then `murmur doctor`. Requests always
wait in `murmur approvals` too.

## Report a problem

Open an issue at https://github.com/silviuiacobivfuture/murmur/issues with the error,
what you did, and the output of `murmur doctor`. Remove names and addresses that you
do not want to publish.
