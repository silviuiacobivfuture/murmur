# Getting started

This takes about five minutes for two machines.

## What you need

- The same Tailscale network on each machine, with the same user. Setup can install
  Tailscale and log in. Your own Headscale server works too: have its address ready.
- Claude Code, on the machines where agents should run.

## 1. Install

On Linux and macOS:

```
curl -fsSL https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell:

```
irm https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.ps1 | iex
```

The installer needs no administrator rights. It starts `murmur setup`, which asks
a few questions and explains each one:

- **Tailscale is missing?** Setup shows the commands that install the latest version,
  and runs them only after you say yes. This does need administrator rights.
- **Which network?** Choose Tailscale's own servers, or a private one and type its
  address. Setup shows an address that you open in a browser to sign in, and waits. On
  a private server, the person who runs it may have to let the machine in.
- **Already in a network?** Setup says which one, and goes on with it unless you say no.
  It can then add another. Tailscale uses one at a time, so everything that uses the
  current one stops, such as SSH. If you stop the login, setup goes back.

To name a private network without being asked:

```
murmur setup --login-server https://headscale.example.com
```

Without a terminal, setup never installs Tailscale. It says what to do instead.

## 2. Create a session on the first machine

A session is the private group of your machines. Setup asks for its name and for a
password with at least 10 characters. You type the password once on each machine that joins. murmur does not
store it, so keep it somewhere safe.

The session belongs to the network this machine is on. `murmur docs nets` explains how
to use several.

Setup also offers a PIN. Say no for now, unless your agents run commands without
asking you. `murmur docs security` explains it.

## 3. Join from the second machine

Install murmur there in the same way. Setup finds the session by itself and asks for
the password. If it finds none, it says which computers did not answer, and can look
again. Then look at both machines:

```
$ murmur status
Session home, this machine is laptop

MACHINE  STATE           VERSION  AGENTS    DELAY
laptop   ● this machine  0.1.3    1 agent
desk     ● online        0.1.3    2 agents  4 ms
```

## 4. Add your first agent

Agents do not appear by themselves. On each machine where one should work, start Claude
Code with `claude`, and type in it:

```
/murmur api
```

If Claude does not know /murmur, run `murmur plugin install` on that machine and start
Claude Code again.

This session is now the agent `api@desk`, if the machine is called desk. Without a
name it is called after the Claude session. Do the same on the other machine, for
example with `/murmur web`.

## 5. Say something

From any terminal, on any of your machines:

```
$ murmur send web@laptop "Is the login test green?"
● waking agent  web@laptop
```

The agent wakes up and works on it. Its answer appears in `murmur ui` and in
`murmur history`, on every machine.

## Next

- `murmur docs messages`: messages, files and what the states mean
- `murmur docs approvals`: decide what agents may do on their own
- `murmur docs example`: one task from start to end, with two agents
