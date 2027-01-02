# Trusted nets

A *net* is one Tailscale or Headscale network. A room belongs to one net at a time. A machine
takes part in the room only while it is on that net and is registered for it.

You need this page if you use more than one such network, for example one at home and one at
work. A new room starts on the network of its first machine. If you use only that network, you
have nothing to do here.

## See where you are

`murmur net` and `murmur net list` show the same:

```
$ murmur net
NET        STATE                 MACHINES      SERVER
home       room, active here     desk, laptop  https://headscale.example.com
tailscale                        desk          https://controlplane.tailscale.com
```

- `room` marks the net of the room.
- `active here` marks the net that this machine is on.
- Below the table you see networks that Tailscale knows on this machine, but that you do not
  trust.

## Add a second net

1. Log in to it with `tailscale login`. For Headscale, add `--login-server=<address>`. On Linux, type
   `sudo` first. Your first network stays saved.
2. Trust it, and give it a name: `murmur net add work`.
3. Choose a machine that may work there: `murmur net allow work laptop`.

To take a machine off a net again, run `murmur net deny work laptop`. When a machine joins the
room, murmur registers it for the net of the room.

## Rename a net, or stop trusting it

```
murmur net rename work office
murmur net remove office
```

You cannot remove the net that the room is on. Move the room to another net first. When you
remove a net, murmur also forgets which machines could work there. If you trust it again later,
you must allow each machine again.

## Switch this machine to another net

**This cuts everything that uses the current network:** SSH, remote desktops, and the page on
your phone.

```
murmur net use work
```

If the login on the new net does not work, murmur goes back to the old network.

On Linux, only root and the operator of Tailscale can switch. Make yourself the operator once in
each network: `sudo tailscale set --operator=$USER`.

## Move the room to another net

1. Run `murmur net move work` on one machine.
2. Run `murmur net use work` on each machine.

Every machine that is online tells you to switch. No machine switches by itself. If a machine was
off during the move, it can refuse to switch. Then run `murmur net move work` on that machine
too, before you switch it.

## The password

Each change on this page needs your murmur password, every time. murmur accepts it only from
you: in a terminal, in the settings of the window, or on the page. It does not accept the
password as an option, through a pipe or inside Claude Code. Thus agents cannot change nets with
murmur.

A program that runs as you can still use the `tailscale` command itself. murmur cannot prevent
that. But it sees that this machine is on another net, and it stops there.

## Messages that you can see

- *This room is on the net work, and this machine is not*: switch the machine with
  `murmur net use work`. Or bring the room to the net of this machine with `murmur net move`.
- *This machine may not work on the net work*: on another machine, run
  `murmur net allow work laptop`.
- *This machine is not logged in to the net work*: log in with `tailscale login`, then try
  again.

`murmur explain` tells you more about each message.
