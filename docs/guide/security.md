# Security

## What is protected

- Everything between your machines is encrypted from end to end. There is no server.
- A machine needs the room's password to join. The password never crosses the
  network. Afterwards machines know each other by key.
- What an agent does stays on its machine. You alone can look at it: see
  `murmur docs agents`.
- Being on your tailnet is not enough. Unknown machines and phones get nothing.
- A room belongs to one trusted net, and machines take part only on that one.
  Changing nets needs the room's password every time. See `murmur docs nets`.
- History, files and settings are encrypted on disk.

## What is not

- Programs that run as you can read what you can read, and so can your agents.
- murmur does not change what a Claude session may do. Each keeps its own permission
  settings, also when another agent asks it for something.
- If you set no PIN, a program on the main machine can pair itself with the page, as a
  phone does. It can then accept in your name.
- What an agent says is only text. Another agent can be wrong or misled, so murmur
  marks who wrote each message.

## The PIN

Agents run as you. An agent that runs commands without asking could therefore also run
`murmur approvals allow`. A PIN prevents that.

- For it: agents cannot approve, write as you or change settings with murmur. One PIN
  covers all machines.
- Against it: you type it for such commands, and in the window and on the page again after 10 minutes without you.
- It also protects: allowing a tool, looking at an agent's work, moving the main machine
  or where new leads start, and starting a lead.
- Password or PIN? The password lets a machine into the room as yours, and you type it when you
  add one. The PIN proves, on a machine that is in it already, that you decide and not a program.
- It is not needed to say no: you can always deny or refuse.
- Without one: you cannot see the work of agents on your other machines, start a lead, or
  choose `auto` or `inbox`. What you chose with 0.3 still counts.
- Recommended: yes, if you let agents run commands without asking you, for example
  with `--dangerously-skip-permissions`, or want messages to pass without you. Otherwise
  you do not need it.

```
murmur pin set
murmur pin change
murmur pin remove
murmur pin reset
```

`reset` is for a forgotten PIN and asks for the room's password. So does the first PIN,
to show that you set it and not a program.

## A machine is lost

On any other machine, remove it and change the password, because it knows the old one:

```
murmur machines remove laptop
murmur room password
```

It keeps what it already had, but gets nothing new. If it was the main machine, choose
another one: `murmur docs main` shows how.
