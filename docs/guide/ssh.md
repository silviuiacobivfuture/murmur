# Your other machines by SSH

You can open a terminal on any of your machines, from any other one. Agents can ask you to run a
single command on another machine. This page tells you how both work, and what they allow.

## Open a machine

```
murmur ssh laptop
murmur ssh laptop -- df -h
murmur ssh laptop --terminal -- htop
```

murmur knows the address, the user name and the port. It also knows how to recognise the SSH
server, because the other machine told it. Thus SSH never asks "Are you sure?".

1. murmur first tries your own SSH setup: your keys, your settings, or Tailscale SSH. If one of
   them works, murmur uses it. This does not need the PIN.
2. If none works, murmur makes a key for this one connection. This needs the PIN.

`--own` uses only your own setup. `--fresh` always makes a new key.

To open a new terminal window with the connection, also on another machine where you sit:

```
murmur ssh laptop --window
murmur ssh laptop --window --on desk
```

If no window opens, nobody is logged in at that desktop, or murmur does not know its terminal. It
then shows a notification there.

## Open a terminal from the screens

Open Machines, choose a machine and go to "Terminal". The part shows if terminals are allowed there,
and has the button to allow them.

- **In the window:** "Open a terminal" opens a terminal window on your desktop. "Open a window on"
  opens it on another machine where you sit. Both need the SSH server of the machine.
- **On the page, also on a phone:** "Open a terminal" opens the terminal inside the page. It needs no SSH
  server. "Open a window on" is there too.

These rules are for a terminal in the page:

- Each new terminal needs the PIN. After 10 minutes without a key, it asks for the PIN again.
- A machine has at most two of them at the same time.
- It ends one minute after you close the page, and after 8 hours at the latest.
- On a phone, a row above the keyboard has Esc, Tab, Ctrl and the arrows.
- Windows cannot show a terminal in the page. Open a window there.
- Agents cannot open one, and cannot see what you type.

**Warning:** the machine that serves the page sees what you type and what the terminal shows. It is one
of your own machines.

## Allow it once for each machine

Before murmur makes a key for a machine, you allow it for that machine. The room needs a PIN.

**Warning:** after this, whoever knows the PIN can work on that machine as you, from each of your
machines.

```
murmur ssh laptop --allow
murmur ssh laptop --check
murmur ssh laptop --forbid
```

- `--allow` lets murmur open the machine. The first time, it asks for the PIN and for your murmur
  password. On the machine itself, the PIN is enough. After an update from murmur 0.6 or older, the first
  time is possible only there. If its SSH server uses another port, add
  `--port 2222`. On the screens, press "Change port" on the page of the machine.
- `murmur machines allow on` gives this yes together with those for new agents and settings. See
  `murmur docs afar`.
- `--check` shows the server, the user and what is missing. It changes nothing.
- `--forbid` ends it. This does not need the PIN. Connections that are open stay open.

If the PIN of the room changes, murmur pauses this. To continue, run `--allow` again and give the
old PIN or the password too. On the machine itself, the new PIN is enough.

If the machine has other rooms with a PIN, allow it in each of them within 10 minutes. The other
machine checks what you type, and never learns it. See `murmur docs security`.

## What murmur changes on the other machine

murmur puts one line at the start of `~/.ssh/authorized_keys` there. It takes the line out when you
are in, and at the latest after 60 seconds. It never changes another line.

- The key is only in the memory of the command that you started. It signs one login.
- The line counts only for the address of your machine. It allows no forwarding.
- If murmur crashes, it takes the line out at its next start. The key is gone in any case.
- If another program looks after the file, such as Nix or a dotfiles tool, murmur does not touch it.

## Turn on the SSH server

murmur never turns on an SSH server. It also never uses the rights of an administrator. If a machine
has no server, `murmur ssh` tells you the steps for its system:

- **Mac:** System Settings > General > Sharing > Remote Login.
- **Linux:** install the OpenSSH server, then run `sudo systemctl enable --now sshd`.
- **Windows:** add the optional feature OpenSSH Server, then start the service `sshd`.

On Windows, murmur cannot add a key for an administrator. Add a key of your own there.

## Commands that agents ask for

An agent can ask to run one command on one of your machines. You always decide, each time. No policy
and no other setting can say yes for you.

You see the agent, the machine, the user, the folder, the reason and the full command. murmur shows
line breaks, tabs and long spaces as signs. It refuses a command with characters that nobody can see.

- Answer in `murmur requests`, in the window, on the page or on your phone. A yes needs the PIN.
- Your yes counts once, for exactly this command. The other machine checks the PIN itself.
- The command runs without a terminal, and nobody can type into it. It ends after 10 minutes.
- The agent gets the first and the last part of a long output.
- The command stays in the history. Do not allow a command that has a password in it.

An agent uses its tools for this. You can also ask from a script:

```
murmur ssh laptop --ask --why "Look for the full disk" -- df -h
```

Agents cannot get an open terminal on another machine. Nobody could check what they type there.

**Warning:** murmur cannot stop an agent that uses your own SSH keys without murmur. An agent runs as
you, so it can do what you can do. These things help:

- Give your keys a passphrase, and add them with `ssh-add -c`. Then each use asks you.
- Use a hardware key that you must touch.
- Remove keys that you do not need. `murmur ssh` works without them.

## Machines of other people

You can open only your own machines. This is also true for your agents. Machines of other Humans in
the room refuse it.
