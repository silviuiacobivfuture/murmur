# Your nets

A *net* is one Tailscale or Headscale network. A room belongs to one net at a time. A machine
takes part in the room only while it is on that net.

You need this page if you use more than one such network, for example one at home and one at
work. A new room starts on the network of its first machine. If you use only that network, you
have nothing to do here.

You have one list of nets. It counts for all your rooms and for all your machines. So you add a
net once, and not in each room. When you start this version for the first time, murmur takes the
nets of all your rooms into the list.

The list needs one password for all your rooms. If you have none, set it with `murmur password`.
Until then, each room has a list of its own.

## See your nets and machines

Run `murmur net`. Or open **Settings**, then **Access**, then **Nets**, in the window or on the
page. You see the same there:

```
$ murmur net
home
example.com on https://headscale.example.com
Rooms: shop
MACHINE              ON THIS NET
desk (this machine)  active now
laptop               signed in

work
work.example on https://controlplane.tailscale.com
No room is on it.
MACHINE              ON THIS NET
desk (this machine)  signed in
laptop               not signed in
```

Each machine has one of these states on each net:

| You see | What it means | What you can do |
|---|---|---|
| active now | The machine is on this net | Nothing |
| signed in | Tailscale has a login there. The machine can switch to this net | Nothing |
| not signed in | The machine cannot switch to this net | Run `tailscale login` on that machine |
| perhaps signed in | Two nets have the same name there | Switch to the net once on that machine |
| unknown | Tailscale does not tell murmur, or that machine did not say it yet | Read the line below it |
| off, seen 14:20 | The machine is off. Or it is on a net where this machine is not | Switch the machine on |

On Linux, Tailscale tells its nets only to root and to its operator. Run
`sudo tailscale set --operator=$USER` once on that machine.

## Add a net that murmur found

If one of your machines is signed in to a net that is not in the list, murmur says so:

```
New net found on laptop: work.example
```

- To add it: press **Add**, and give it a name. In a terminal, run
  `murmur net add work --found work.example`.
- If you do not want it: press **Ignore**. In a terminal, run `murmur net ignore work.example`. You
  can still add it later.

murmur adds no net by itself.

Tailscale does not tell murmur the server of a net that was never active. Then you cannot add the
net yet. Switch to it once on that machine with `tailscale switch`.

To add the network that this machine is on now, run `murmur net add work`.

If a machine is not signed in to any second net, log in there first. Run
`murmur setup --login-server <address>` or `tailscale login`. Your first network stays saved.

## Rename a net, remove it, or take a machine off it

```
murmur net rename work office
murmur net remove office
murmur net deny work laptop
murmur net allow work laptop
```

You cannot remove a net that one of your rooms is on. Move the room to another net first. The
login in Tailscale stays.

`murmur net deny` takes a machine off a net. The other machines then do not connect to it there.
`murmur net allow` lets it work there again.

## Move a room to another net

murmur can move a room and its machines in one step. You do it on a machine that comes along.

1. Run `murmur net move work`. Or press **Move a room here** at the net.
2. Read what happens. Nothing changes before you say yes.
3. Say yes, and type your murmur password.
4. Look how far each machine is. This can take two minutes.

Before your yes you see, for each machine:

- if it moves, and if not, why not
- its agents in this room
- its other rooms that it cannot reach after the move. A machine uses one net at a time

**Warning:** on the machines that move, all connections end for a moment. This includes SSH, remote
desktops, and the page on your phone.

### If a machine cannot come

murmur tells you, and you decide. You can move the room without that machine. Or you can stop, and
sign the machine in first. Agents on a machine that does not come get nothing from the room until
it is on the new net too.

| You see | What you can do |
|---|---|
| not signed in to that net | Run `tailscale login` on that machine, then start again |
| it is off, or on another net | Switch it on, then start again. Or run `murmur net move work` on it later |
| you took it off that net | Run `murmur net allow work laptop`, then start again |
| it belongs to somebody else | Ask its owner to sign in to that net, and to switch after the move |

To leave a machine on its net, press **Leave it out**. In a terminal, run
`murmur net move work --stay laptop`.

### If something fails

A machine that does not reach this machine on the new net goes back to its old net after two
minutes. You see "did not come in time, and went back". If this machine cannot switch, the room
stays on its old net, and the other machines go back.

### Take a move back

Run `murmur net back`, or press **Take it back to home**. The room goes back, with the machines that
moved. You can take back only the last move, once, and only on the machine where you started it.

## Switch only this machine to another net

**This cuts everything that uses the current network:** SSH, remote desktops, and the page on
your phone.

```
murmur net use work
```

If the login on the new net does not work, murmur goes back to the old network.

On Linux, only root and the operator of Tailscale can switch. Make yourself the operator once in
each network: `sudo tailscale set --operator=$USER`.

## Rooms of somebody else

If you are a guest in a room, its owner decides about its net. Your list shows the room and its
net. You switch your machine yourself with `murmur net use`.

## The password

Each change on this page needs your murmur password, every time. murmur accepts it only from
you: in a terminal, in the window, or on the page. It does not accept the
password as an option, through a pipe or inside Claude Code. Thus agents cannot change nets with
murmur.

When you move a room, your other machines switch only if they see your password too. So a machine
that somebody stole cannot move your other machines to another net.

A program that runs as you can still use the `tailscale` command itself. murmur cannot prevent
that. But it sees that this machine is on another net, and it stops there.

## Messages that you can see

- *This room is on the net work, and this machine is not*: switch the machine with
  `murmur net use work`. Or bring the room to the net of this machine with `murmur net move`.
- *This machine may not work on the net work*: on another machine, run
  `murmur net allow work laptop`.
- *This machine is not logged in to the net work*: log in with `tailscale login`, then try
  again.
- *Something changed after murmur showed what the move does*: look at the move again, then say yes.
- *Another room still moves*: wait until it is over. `murmur net` shows how far it is.

`murmur explain` tells you more about each message.
