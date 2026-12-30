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

The installer needs no administrator rights. It starts `murmur setup`, which leads
through a few steps, shows how far you are, and explains each new word:

```
✓ ✓ ● ○ ○  Step 3 of 5  Your room
```

- **Answer** with the arrow keys and Enter, or type the number of a choice. For yes or
  no, `y` or `n` is enough. The marked answer is the one that Enter takes.
- **Stop** with Escape or Ctrl+C at any time. What is done stays done, and `murmur setup`
  goes on from there.
- **With a screen reader**, or if the keys do not work, start it as
  `NO_COLOR=1 murmur setup`. It then asks with plain lines, and you type each answer. In
  PowerShell, type `$env:NO_COLOR=1` first.

About your network:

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

## 2. Create a room on the first machine

A room is the private group of your machines. Setup first looks for one on your other
machines. If there is none, it asks what you would like:

- **Look again:** your room is on another machine, which is off or does not run murmur.
- **Join by address:** you know the name or address of that machine.
- **Create a new room:** this is your first machine. Do not choose this if you have a
  room already: the machines of two rooms do not see each other.
- **Stop, and fix the network first:** nothing is created.

For a new room it asks for a name, and for a password with at least 10 characters. You
type the password once on each machine that joins. murmur cannot show it again, so keep it
somewhere safe. You can keep it as your default for rooms that you create later, and the PIN
too: see `murmur docs rooms`.

The room belongs to the network this machine is on. `murmur docs nets` explains how
to use several.

Setup also offers a PIN. Say no for now, unless your agents run commands without
asking you. You also need one before messages may pass without you, and can set it then
with `murmur pin set`. `murmur docs security` explains it.

Then setup asks which Claude Code sessions of this machine should work in the room, and
which one leads. A room needs a lead, which gives out the work, and at least one worker.
Until then it says that it is not ready. You can skip this and do it later with
`murmur room agents`, or as in step 4.

## 3. Join from the second machine

Install murmur there in the same way. Setup finds the room by itself and asks for
the password. If it finds none, it says which computers did not answer, and offers the same
choices as above. Then type `murmur`, or `murmur status`, to see how things are:

```
$ murmur
Room          home  yours
This machine  laptop
Main machine  desk
Page          https://desk.example.ts.net/
Lead          api@desk  coordinates the other agents

Waits for you  1  ──────────────────────────────────────────
? web@laptop writes to api@desk
  Could you add expires_at?
  `murmur approvals allow 3f9c2a-7` or `murmur approvals deny 3f9c2a-7`

Machines and their agents  2 of 2 online  ──────────────────
● laptop                  this machine  murmur 0.3.0
  └─ web                  ○ idle         2m    Ran the login test
● desk                    online  main machine  murmur 0.3.0
  └─ api  lead            ● working      3m    Running tests
```

`murmur status --live` keeps this on the screen. Move with the arrow keys, open something
with Enter, answer what waits, and leave with `q`.

Forgot what a word means? `murmur concepts` shows what is what, with your own names.

## 4. Add your first agent

Agents do not appear by themselves. On each machine where one should work, start Claude
Code with `claude`, and type in it:

```
/murmur api
```

If Claude does not know /murmur, run `murmur plugin install` on that machine and start
Claude Code again.

This Claude session is now the agent `api@desk`, if the machine is called desk. Without a
name, the agent is called after the Claude session. Do the same on the other machine, for
example with `/murmur review`.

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
