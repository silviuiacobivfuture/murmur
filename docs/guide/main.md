# The main machine

One of your machines is the main one. It serves the page that you open on your phone or
in a browser, for all of your rooms. Agents and messages do not need it: they work on
every machine, and go straight from one to the other.

```
$ murmur main
Main machine  desk  this one
Page          https://desk.example.ts.net:47801/

If desk is away for 2 minutes, the first of these that is on takes over: laptop.
```

The machine where you created your first room is the main one, until you choose
another.

## When it is off

- **For 2 minutes, nothing happens.** A restart changes nothing.
- **Then another machine stands in.** It serves the page, and murmur tells you. Choose
  who is first:

```
murmur main order laptop
```

- **Your phone follows.** An open page looks for the machine that stands in, and is let
  in without a new code. If the browser shows only its own error, open the address of
  that machine. The settings list the addresses under "If this machine is off".
- **When it is back,** it takes nothing by itself. After 5 minutes it asks you once
  whether it should be the main machine again. Say no, and the other one goes on.

Machines with murmur 0.2 or older cannot stand in.

## Move it on purpose

Do this before you switch the main machine off for a long time. Both machines must be on:

```
murmur main laptop
```

That only asks. An agent could type it too, so it moves nothing before **you** accept it,
in one of two ways:

- **On the page or your phone:** once. This counts for both machines.
- **In a terminal or in murmur's window:** on both machines, one after the other.

In a terminal, look at it first. This also shows its ID:

```
murmur requests
murmur requests accept 3f9c2a-7
murmur requests deny 3f9c2a-7
murmur requests withdraw 3f9c2a-7
```

`murmur status --live` can do the same: open the request with Enter, then press `a` or `d`.

- If you set a PIN, asking and accepting need it. Refusing does not.
- No is final: one side that refuses ends the request.
- It ends by itself after 10 minutes, and when one of the two goes offline.
- The new machine has a minute to start. If it cannot, everything stays as it was.
- Accepting does not work inside Claude Code or in a script.

The page is then at the address of the new machine. The old address shows the way there,
as long as that machine is on. Phones that you paired before are taken along.

## The main machine is broken or gone

Wait until another machine stands in, which takes 2 minutes. `murmur main` says which one.
Then ask to make that one the main machine for good, here laptop:

```
murmur main laptop
```

Nobody can ask the old machine any more. So here only an answer **on the page** of the new
machine counts, on your phone or in a browser. `murmur requests` shows this too. If you
have no phone, `murmur ui --page` on that machine opens its page.

If the old machine was lost or stolen, remove it as well: see `murmur docs security`.

## Where new leads start

In each room, a new lead starts on one of your machines if you name no other one. That
need not be the main one, and nothing else depends on it. The first line shows which
machine it is, and the second one asks to change it:

```
murmur lead
murmur lead --on laptop
```

You accept this in the same way, with `murmur requests` on both machines or once on the
page. While that machine is off, another one of yours stands in for it, first of all the
main one. In a room of somebody else, only they decide this.

## No page at all

`murmur web disable` turns the page off, on all of your machines. `murmur web enable`
turns it on again.
