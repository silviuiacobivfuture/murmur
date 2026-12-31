# The main machine

The main machine is the one of your machines that serves the page. The page is what you open
on your phone or in a browser. One machine serves it for all of your rooms.

You need this page of the guide when you switch that machine off, replace it or lose it.
Agents and messages do not need the main machine. They work on every machine, and messages go
straight from one machine to the other.

## See which machine it is

```
$ murmur main
Main machine  desk  this one
Page          https://desk.example.ts.net:47801/

If desk is away for 2 minutes, the first of these that is on takes over: laptop.
```

The machine where you created your first room is the main machine. It stays the main machine
until you choose another one.

## When the main machine is off

- **For 2 minutes, nothing happens.** A restart changes nothing.
- **Then another machine stands in.** It serves the page, and murmur tells you.
- **Your phone follows.** An open page looks for the machine that stands in. That machine lets
  the phone in without a new code.
- **When the main machine is back, it does not take the page by itself.** After 5 minutes it
  asks you once if it must be the main machine again. If you say no, the other machine
  continues.

To choose which machine stands in first, type its name:

```
murmur main order laptop
```

If the browser shows only its own error, open the address of the machine that stands in. The
settings show the addresses under "If this machine is off".

Machines with murmur 0.2 or older cannot stand in.

## Move the page to another machine

Do this before you switch the main machine off for a long time. Both machines must be on.

1. Ask for the change. In this example, the page goes to laptop:

```
murmur main laptop
```

2. Accept the request in one of these two ways:

- **On the page or on your phone:** accept it once. This counts for both machines.
- **In a terminal or in the window:** accept it on both machines, one after the other.

The first step moves nothing, because an agent can type that command too. Only **you** can
accept it.

In a terminal, look at the request first. This also shows its ID. Then accept it, refuse it, or
take your own request back:

```
murmur requests
murmur requests accept 3f9c2a-7
murmur requests deny 3f9c2a-7
murmur requests withdraw 3f9c2a-7
```

You can also use `murmur status --live`. Open the request with Enter, then press `a` to accept
or `d` to deny.

- If you set a PIN, you must type it to ask and to accept. You do not need it to refuse.
- If one side refuses, the request ends.
- The request also ends after 10 minutes, or when one of the two machines goes offline.
- The new machine has one minute to start. If it cannot start, nothing changes.
- You cannot accept inside Claude Code or in a script.

The page then has the address of the new machine. While the old machine is on, its address shows
you the new one. You do not have to pair your phones again.

## When the main machine is broken or gone

1. Wait 2 minutes, until another machine stands in.
2. Run `murmur main` to see which machine that is.
3. Ask to make it the main machine permanently. If it is laptop, run `murmur main laptop`.
4. Accept the request **on the page** of the new machine, on your phone or in a browser.

The old machine cannot answer, so only an answer on the page counts here. `murmur requests`
shows this too. If you have no phone, run `murmur ui --page` on the new machine to open its
page.

If the old machine was lost or stolen, remove it also. See `murmur docs security`.

## Where a new lead starts

The lead is the agent that leads a room. When you start a new lead, you can name a machine for
it. If you name none, the lead starts on the machine that the room has for this. That machine is
not always the main machine, and nothing else depends on it.

The first line shows which machine it is. The second line asks to change it:

```
murmur lead
murmur lead --on laptop
```

Accept this in the same way: with `murmur requests` on both machines, or once on the page. While
that machine is off, another one of your machines stands in for it. The main machine is the
first choice. In a room of another Human, only that Human decides this.

## Turn the page off

```
murmur web disable
murmur web enable
```

`disable` turns the page off on all of your machines. `enable` turns it on again.
