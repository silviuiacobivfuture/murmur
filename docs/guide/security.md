# Security

## What is protected

- Everything between your machines is encrypted from end to end. There is no server.
- A machine needs the session's password to join. The password never crosses the
  network. Afterwards machines know each other by key.
- Being on your tailnet is not enough. Unknown machines and phones get nothing.
- A session belongs to one trusted net, and machines take part only on that one.
  Changing nets needs the session's password every time. See `murmur docs nets`.
- History, files and settings are encrypted on disk.

## What is not

- Programs that run as you can read what you can read, and so can your agents.
- murmur does not change what a Claude session may do. Each keeps its own permission
  settings, also when another agent asks it for something.
- What an agent says is only text. Another agent can be wrong or misled, so murmur
  marks who wrote each message.

## The PIN

Agents run as you. An agent that runs commands without asking could therefore also run
`murmur approvals allow`. A PIN prevents that.

- For it: agents cannot approve, write as you or change settings with murmur. One PIN
  covers all machines.
- Against it: you type it for such commands, and in the window again after 10 minutes.
- Recommended: yes, if you let agents run commands without asking you, for example
  with `--dangerously-skip-permissions`. Otherwise you do not need it.

```
murmur pin set
murmur pin change
murmur pin remove
murmur pin reset
```

`reset` is for a forgotten PIN and asks for the session's password. So does the first PIN,
to show that you set it and not a program.

## A machine is lost

On any other machine, remove it and change the password, because it knows the old one:

```
murmur machines remove laptop
murmur session password
```

It keeps what it already had, but gets nothing new.
