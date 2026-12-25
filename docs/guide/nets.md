# Trusted nets

A *net* is one Tailscale or Headscale network. A session belongs to one net at a time.
Machines take part only while they are on that net and registered for it.

A new session starts on the network its first machine is on. If you use only that one,
there is nothing to do here.

## See where you are

```
$ murmur net
NET        STATE                 MACHINES      SERVER
home       session, active here  desk, laptop  https://headscale.example.com
tailscale                        desk          https://controlplane.tailscale.com
```

`session` marks the net of the session, `active here` the one this machine is on.
Networks that Tailscale knows on this machine, but that you do not trust, are listed
below.

## Add a second net

1. Log in to it: `murmur setup --login-server <address>`, or `tailscale login`.
   Your first network stays saved.
2. Trust it under a name of your choice: `murmur net add work`.
3. Choose who may work there: `murmur net allow work laptop`. `murmur net deny`
   takes a machine off again.

A machine that joins the session is registered for the session's net by itself.

## Switch this machine

```
murmur net use work
```

This cuts everything that uses the current network: SSH, remote desktops, and the page
on your phone. If the login there does not work, murmur goes back to the old network.

On Linux, only root and Tailscale's operator may switch. Make yourself the operator
once in each network: `sudo tailscale set --operator=$USER`.

## Move the session

```
murmur net move work
```

Every machine that is online hears of it and tells you to switch. No machine switches
by itself. Then run `murmur net use work` on each one. If a machine was off meanwhile
and refuses, run `murmur net move work` there too, before you switch it.

## The password

Every change asks for the session's password, each time. murmur takes it only from you:
in a terminal, in the window's settings, or on the page. It does not accept it as an
option, through a pipe or inside Claude Code, so agents cannot change nets with murmur.

A program that runs as you can still use the `tailscale` command itself. murmur notices
that this machine is on another net and stops there, but cannot prevent it.

## Messages you may see

- *This session is on the net work, and this machine is not*: switch with
  `murmur net use work`, or bring the session here with `murmur net move`.
- *This machine may not work on the net work*: allow it on another machine with
  `murmur net allow work laptop`.
- *This machine is not logged in to the net work*: log in with `tailscale login`,
  then try again.

`murmur explain` says more about each.
