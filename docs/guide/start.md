# Getting started

Three steps lead to the first answer of an agent:

1. **This machine is on the net.**
2. **Your room and your password.**
3. **The first agent answers.**

The terminal, the window and the page show the same steps with the same words.

## What you need

- Tailscale on each machine, signed in with the same user. Your own Headscale server works too.
  If something is missing, setup offers to install Tailscale and to sign in.
- Claude Code on the machines where agents work.

## 1. Install

On Linux and macOS, run this command:

```
curl -fsSL https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.sh | sh
```

On Windows, run this command in PowerShell:

```
irm https://github.com/silviuiacobivfuture/murmur/releases/latest/download/install.ps1 | iex
```

The installer needs no administrator rights. It starts `murmur setup`, which leads you
through the three steps. Setup shows how far you are, and explains each new word:

```
✓ ● ○  Step 2 of 3  Your room and your password
```

- **To answer,** use the arrow keys and Enter, or type the number of a choice. For yes or
  no, type `y` or `n`. Enter takes the marked answer.
- **To stop,** press Escape or Ctrl+C at any time. What is done stays done. To continue,
  run `murmur setup` again. It goes on at the step where you stopped.
- **If you use a screen reader,** or if the keys do not work, run
  `NO_COLOR=1 murmur setup`. Setup then uses plain lines, and you type each answer. In
  PowerShell, type `$env:NO_COLOR=1` first.

## 2. Go through the three steps

### Step 1: This machine is on the net

murmur looks at Tailscale, and starts itself in the background after your yes. If Tailscale is
ready, there is no question about it.

If something is missing, setup says what it is and why it matters. Then it shows the exact command
and asks. murmur runs the command only after you type `y`.

- **If you say yes,** murmur does it. This needs administrator rights, so your system can ask for
  your password. murmur does not see it.
- **If you say no,** do it yourself in another terminal. Setup shows the command and waits up to 10
  minutes. It goes on by itself when it is done.

| What setup says | What murmur offers, or what you do |
|---|---|
| Tailscale is not installed on this machine | Install the latest version |
| Tailscale does not answer on this machine | Start its service. On Windows, you do this |
| Tailscale is not signed in on this machine | Choose a network, and sign in |
| Tailscale is turned off on this machine | Turn it on |
| The net did not let this machine in yet | Ask the administrator of the net |
| The net does not reach this machine now | Connect it to the Internet. Setup goes on, but cannot find your other machines |
| This machine is on another net | Sign in to the net that you named |
| An older version of murmur runs | Say yes, and murmur starts again in the new version |

**To choose a network,** take Tailscale's own servers, or type the address of a private server, such
as Headscale. murmur tries the address first. Then it shows a page to open in a browser. Sign in
there. On a private server, its owner may have to let the machine in.

If the machine is in a network already, setup says which one and uses it. To use another one, name
its server:

```
murmur setup --login-server https://headscale.example.com
```

For Tailscale's own servers, the address is `https://controlplane.tailscale.com`. If the login fails
or you stop it, murmur goes back to the network from before.

**Warning:** Tailscale uses one network at a time. If you change it, everything that uses the
network of now stops, such as SSH.

### Step 2: Your room and your password

A room is the private group of your machines. Setup first looks for murmur on your other
machines. If it finds them, it offers to log in there first. See part 3.

If it finds nothing, it gives you these choices:

- **Look again:** your room is on another machine, which is off or does not run murmur.
- **Join by address:** you know the name or address of that machine.
- **Create a new room:** this is your first machine. If you have a room already, do not
  choose this. The machines of two rooms do not see each other.
- **Stop, and fix the network first:** murmur creates nothing.

For a new room, do these steps:

1. **Type a name for the room,** or press Enter for `home`.
2. **Type a password** with at least 10 characters. It is for you, and the same for all your
   machines and rooms. You type it once on each machine, and after each start of the computer.
3. **Keep the password in a safe place.** murmur cannot show it again.
4. **Choose if you want a PIN.** Say no for now, unless your agents run commands without
   asking you.

The machine gets the name that it has in the network. Setup says it and does not ask. To change it,
run `murmur machines rename`, or start setup with `--machine` and a name.

Good to know:

- `murmur docs login` says when murmur asks for the password, and what to do if you forget it.
- Messages can pass without you only if the room has a PIN. You can set it later with
  `murmur pin set`. `murmur docs security` explains it.
- The room belongs to the network that this machine is on. `murmur docs nets` explains how
  to use several.

### Step 3: The first agent answers

An agent is a Claude session in the room. Setup first asks if it can add murmur to Claude Code.
Then choose one of these:

- **New agent:** type its folder. murmur opens Claude Code there in a window. This needs
  your permission for that folder, and a PIN.
- **Add a Claude that is open:** choose a Claude session that runs on this machine now.
- **Look again:** you typed `/murmur` in Claude Code yourself. See part 5.

Then press Enter to send the first message. Setup waits for the answer. When it comes, your room
works.

## 3. Join from the second machine

1. Install murmur there in the same way. Setup finds the room by itself.
2. Choose "Log in with your murmur password", and type the password. Then choose the rooms.
3. Look at the first machine. The new machine appears there by itself.

If setup finds no room, it says which computers did not answer. It then offers the same
choices as above. Without setup, use `murmur join`, and `--through desk` to name a machine
that is in the room.

```
$ murmur
Room          home  yours
This machine  laptop
Page          http://desk.example.ts.net:47801/
Lead          api@desk  coordinates the other agents

Waits for you  1  ──────────────────────────────────────────
? web@laptop writes to api@desk
  Could you add expires_at?
  `murmur approvals allow 3f9c2a-7` or `murmur approvals deny 3f9c2a-7`

Machines and their agents  2 of 2 online  ──────────────────
● laptop                  this machine  murmur 0.9.0
  └─ web                  ○ idle         2m    Ran the login test
● desk                    online  murmur 0.9.0
  └─ api  lead            ● working      3m    Running tests
```

`murmur status --live` keeps this on the screen. Move with the arrow keys, and open
something with Enter. You can answer what waits. Press `q` to leave.

If you forgot what a word means, open "Help" in murmur, or run `murmur concepts`. The command
explains the words with your own names.

## 4. Add what you want

After the first answer, setup shows one list of what you can add. Choose "Nothing now" to leave it.
All of it is optional:

- **Your other machines.** You copy one command, and paste it on the other machine. murmur
  notices by itself when the machine is in the room.
- **More agents,** and **a worker.** The lead gives out the work, and murmur chooses it. See
  `murmur room agents`.
- **Messages between agents.** You choose Ask or Auto. With Ask, you read each message
  first, and the work waits for you. With Auto, messages arrive immediately, and agents can
  start work that you did not read. Auto needs a PIN.
- **Shortcuts** to copy and paste, **your phone, a PIN, tasks with Plane,** and **a colleague.**

Good to know:

- **The list looks at the real state.** If you do a step in another way, it is done too.
- **In the window and on the page,** the three steps are there from the start, also before this
  machine is in a room. Later, they are in the Inbox until an agent answered.
- **To hide them,** press "Hide". To open the whole list, press "Open the list" in Settings.
- **To leave out something,** press "Skip". The three steps cannot be skipped.
- **In a terminal,** run `murmur setup` again at any time. `murmur status` names the next step in
  one line.

## 5. Add an agent yourself

You can also add an agent without setup. On each machine where an agent works:

1. Start Claude Code with `claude`.
2. Type this in it:

```
/murmur api
```

If Claude does not know /murmur, run `murmur plugin install` on that machine. Then start
Claude Code again.

You can also let murmur start Claude, on any of your machines. See "Start an agent on any
machine" in `murmur docs agents`.

This Claude session is now an agent. If the machine is called desk, its address is
`api@desk`. Without a name, the agent gets the name of the Claude session. Do the same on
the other machine, for example with `/murmur review`.

## 6. Say something

Use any terminal on any of your machines:

```
$ murmur send web@laptop "Is the login test green?"
● waking agent  web@laptop
```

The agent wakes up and works on it. Its answer appears in `murmur ui` and in
`murmur history`, on every machine.

## Setup in a script

Setup can also run without questions. The first line creates a room. The others join one:

```
cat password.txt | murmur setup --create home --machine desk --password-stdin --no-pin --yes
cat password.txt | murmur setup --join home --through desk --password-stdin --yes
cat password.txt | murmur join home --machine laptop --another --password-stdin
```

- `--password-stdin` reads the password from the first line. Delete the file afterwards.
- `--machine` gives this machine its name in the room. Without it, murmur takes the name in
  the network.
- `--no-pin` offers no PIN, and `--no-autostart` does not start murmur at login.
- `--default-pin` takes your default PIN. See `murmur docs rooms`.
- If murmur has a password already, a new room does not need one.
- `--another` joins one more room without a question, if this machine is in a room already.

Without a terminal, or with `--yes`, setup never installs Tailscale and never signs in. It shows the
command, and stops.

## Next

- `murmur docs flows`: everything you can do, as short stories
- `murmur docs messages`: messages, files and what the states mean
- `murmur docs approvals`: decide what agents may do without you
- `murmur docs example`: one task from start to end, with two agents
