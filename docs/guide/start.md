# Getting started

You need about five minutes for two machines.

## What you need

- The same Tailscale network on each machine, with the same user. Setup can install
  Tailscale and log in.
- If you have your own Headscale server, its address. It works too.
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
through a few steps. Setup shows how far you are, and explains each new word:

```
✓ ✓ ● ○ ○  Step 3 of 5  Your room
```

- **To answer,** use the arrow keys and Enter, or type the number of a choice. For yes or
  no, type `y` or `n`. Enter takes the marked answer.
- **To stop,** press Escape or Ctrl+C at any time. What is done stays done. To continue,
  run `murmur setup` again.
- **If you use a screen reader,** or if the keys do not work, run
  `NO_COLOR=1 murmur setup`. Setup then uses plain lines, and you type each answer. In
  PowerShell, type `$env:NO_COLOR=1` first.

About your network:

- **If Tailscale is missing,** setup shows the commands that install the latest version. It
  runs them only after you say yes. This step needs administrator rights.
- **If you must choose a network,** take Tailscale's own servers, or type the address of a
  private one. Setup shows an address. Open it in a browser and sign in. Setup waits.
  On a private server, its owner may have to let the machine in.
- **If the machine is already in a network,** setup says which one, and uses it unless you
  say no. Setup can then add another one.

**Warning:** Tailscale uses one network at a time. If you add another one, everything that
uses the current one stops, such as SSH. If you stop the login, setup goes back.

To name a private network before setup asks:

```
murmur setup --login-server https://headscale.example.com
```

## 2. Create a room on the first machine

A room is the private group of your machines. Setup first looks for a room on your other
machines. If it finds none, it gives you these choices:

- **Look again:** your room is on another machine, which is off or does not run murmur.
- **Join by address:** you know the name or address of that machine.
- **Create a new room:** this is your first machine. If you have a room already, do not
  choose this. The machines of two rooms do not see each other.
- **Stop, and fix the network first:** murmur creates nothing.

For a new room, do these steps:

1. **Type a name for the room.**
2. **Type a password** with at least 10 characters. It is for you, and the same for all your
   machines and rooms. You type it once on each machine, and after each start of the computer.
3. **Keep the password in a safe place.** murmur cannot show it again.
4. **Choose if you want a PIN.** Say no for now, unless your agents run commands without
   asking you.

Setup then shows the list "Set up your room" and leads you through it. See step 4.

Good to know:

- `murmur docs login` says when murmur asks for the password, and what to do if you forget it.
- Messages can pass without you only if the room has a PIN. You can set it later with
  `murmur pin set`. `murmur docs security` explains it.
- A room needs a lead, which gives out the work, and at least one worker. Until then it
  says that it is not ready. You can choose them later with `murmur room agents`, or as in
  step 4.
- The room belongs to the network that this machine is on. `murmur docs nets` explains how
  to use several.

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
● laptop                  this machine  murmur 0.7.0
  └─ web                  ○ idle         2m    Ran the login test
● desk                    online  murmur 0.7.0
  └─ api  lead            ● working      3m    Running tests
```

`murmur status --live` keeps this on the screen. Move with the arrow keys, and open
something with Enter. You can answer what waits. Press `q` to leave.

If you forgot what a word means, open "Help" in murmur, or run `murmur concepts`. The command
explains the words with your own names.

## 4. Follow the list "Set up your room"

A new room needs a few more things before it works. murmur shows them as a list, with the
same words in the terminal, in the window and on the page:

1. **A room for this machine.**
2. **Your other machines.** You copy one command, and paste it on the other machine. murmur
   notices by itself when the machine is in the room.
3. **Agents.** For each machine, the list says what is missing: Claude Code, its plugin, or
   an agent. A room needs two agents or more.
4. **A lead and a worker.**
5. **Messages between agents.** You choose Ask or Auto. With Ask, you read each message
   first, and the work waits for you. With Auto, messages arrive immediately, and agents can
   start work that you did not read. Auto needs a PIN.
6. **Your first message.** This step is done when an agent answers.

Below them are things that you can add: shortcuts to copy and paste, your phone, a PIN,
tasks with Plane, and a colleague.

- **The list looks at the real state.** If you do a step in another way, it is done too.
- **To leave out a step,** press "Skip". Steps 1, 3, 4 and 6 cannot be skipped, because a
  room does not work without them.
- **In the window and on the page,** the list is in the Inbox until the room works.
- **To hide it,** press "Hide". To open it again, press "Open the list" in Settings.
- **In a terminal,** run `murmur setup` again at any time. It continues with the next step.
  `murmur status` names that step in one line.

You can also do the steps without the list. The next two parts say how.

## 5. Add your first agent

Agents do not appear by themselves. On each machine where an agent works:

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

Without a terminal, setup never installs Tailscale. It says what to do instead.

## Next

- `murmur docs flows`: everything you can do, as short stories
- `murmur docs messages`: messages, files and what the states mean
- `murmur docs approvals`: decide what agents may do without you
- `murmur docs example`: one task from start to end, with two agents
