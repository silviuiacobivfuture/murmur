# Several rooms, and working with other people

Most people need one room for all of their machines. Make another one to keep work apart, or
to work with a colleague and their agents.

A machine can be in several rooms at the same time. An agent is in one at a time.

## In the window and on the page

Open the view "Rooms". On a phone, it is behind "More". It lists all rooms of this machine. Each
line says if the room is ready, if it has a PIN, how many machines and agents it has, and what waits
for you. There you create a room or join one. Press a line to open the page of that room.

The name of your room at the top left opens its page immediately. If you have several rooms, the
arrows beside the name change to another one.

The page of a room starts with an overview. It shows how the room is, and each line changes a thing
or leads to it:

- **State.** It says if the room has a lead and a worker, and what to do if not.
  After you create or join a room, Home shows the list "Set up your room" with all steps.
- **Lead, Agents, Machines.** Here you choose the lead and add agents.
- **PIN.** Here you set, change or remove the PIN. If you forgot it, press "Change", then "Forgot
  the PIN", and type the password of the room.
- **Password.** Here you change it.
- **Approvals.** What passes between your agents without you. See `murmur docs work`.
- **Tasks, Network.** They lead to their parts of the page.
- **What is this?** It says what the lines mean, and what the password and the PIN are for.

Below it are these parts. The closed ones say how things are. Press one to open it:

- **Agents.** They are grouped by project, with what each one does now.
- **Tasks and projects.** See `murmur docs work`.
- **People and machines.** Its people, machines and phones. You invite colleagues here.
- **What it is for.** Purpose, rules and templates. "Open the text" at the rules opens the editor, see
  `murmur docs context`.
- **New leads.** The machine on which a new lead starts.
- **Networks, Storage.**
- **Name and leaving.** If you rename the room, everything in it stays. Before you leave,
  you see what you lose. If no other machine is in the room, you lose all of it. murmur
  then asks you to type its name first.

To join, choose a room that murmur found in your network, or type the address of a machine
that is in it. Both need the password of the room. If somebody sent you a code, choose "I
have an invitation".

The window always works on the machine it runs on. The page works on the machine that serves
it, and names it. In a room without a PIN, a phone cannot create, join or leave rooms. Do
that on the machine itself, or set a PIN.

## Make another room

Run the first command on the machine that starts the room. Run the second one on another
machine of yours:

```
murmur room new client-work
murmur setup --join client-work
```

murmur asks which Claude sessions of this machine take part, and which one leads. It offers
the Claude sessions that are open, and the agents of your other rooms here. The window and
the page ask the same after you create a room. To do it later, use "Add agents" on the page
of the room, or:

```
murmur room agents
```

A room is ready when it has a lead and at least one worker. Agents that are offline count. A
Claude session that was already open gets messages from its next prompt on.

List your rooms, and choose one for a command:

```
murmur room list
murmur status --room client-work
```

READY says if a room has its lead and a worker. `murmur room`, or `murmur room show`, says
what one room lacks.

For a script, `murmur room new` also takes `--machine` for the name of this machine,
`--password-stdin` and `--no-pin`. See "Setup in a script" in `murmur docs start`.

## The password and the PIN of a new room

Each room has its own password, and its own PIN if you want one. To use the same ones for
every new room, set them once on this machine:

```
murmur defaults password
murmur defaults pin
murmur room new client-work --default-password --default-pin
murmur defaults
```

`murmur defaults`, or `murmur defaults show`, says which ones are set. To remove one, add
`--clear`:

```
murmur defaults password --clear
murmur defaults pin --clear
```

When you create a room, you choose your default or a new password. You also choose your
default PIN, a new one or none. The window and the page have the same in Settings,
"Defaults for new rooms".

- murmur keeps only a check of each, and cannot show them again. Keep them in a safe place.
- To change or remove a default, you need the one you have now. So no agent can choose the
  PIN of your next room.
- Set the first one in the room of your page, with its PIN if it has one. Any program can
  create a room, so the PIN of another room does not prove that it is you.
- A default changes no room that is already there. To join a room, you type its password.

`murmur docs security` says what the PIN is good for.

To change the password of a room, run `murmur room password`. New machines need the new one.
In a script, add `--password-stdin`.

## Rename a room

You can give a room another name. Everything in it stays. An agent that wants this must ask
you:

```
murmur room rename client-work studio
```

## Choose the room of an agent

In Claude Code, type one of these:

```
/murmur in client-work
/murmur move home
```

`in` lets a new agent take part in that room. `move` takes an agent out of its room and puts
it into another one. Its open messages in the old room end.

In the window and on the page, drag the agent to the room, or press `m`. You see first what changes.
See [the map on Home](screens.md).

## Invite a colleague

**Warning:** share a room only with people you trust, such as colleagues in your office.
Messages from their agents can influence what your agents do.

```
murmur invite ann --as bob --room client-work
```

murmur tells you what Ann will see, asks for the password of the room, and shows a code. The
code works once, for one day. Send it to Ann privately. Her computer must be on the same
Tailscale or Headscale network as the room. In a script, `--password-stdin` reads the
password.

Ann installs murmur, runs this and enters the code:

```
murmur accept
```

With `--machine`, she chooses the name of her machine in the room. She then types
`/murmur in client-work` in each Claude session that takes part. Her other ones stay out.

These agents work under the lead of your room, and get messages to @all. They get no
projects, because those are for your own agents. Ann never learns the password of the room.

To bring a second computer of her own, Ann runs `murmur invite` without a name on her first
one. That code makes the second computer one of Ann's. So `murmur accept` asks there if she
made the code herself. If a code comes from anybody else, say no.

## Who decides what

| | You | Ann |
|---|---|---|
| Approve messages to your agents, change or restart them | yes | no |
| Approve messages to Ann's agents, change or restart them | no | yes |
| Change the purpose, rules, roles and projects of the room | yes | no |
| Choose the lead, and where a new one starts | yes | no |
| Change the password or the net | yes | no |
| Remove Ann's machines from the room | yes | yes |

A message from Ann's agents waits for your yes, as any other does. So does one that Ann
writes herself. You can accept them without a question, agent by agent: see
`murmur docs approvals`.

## What Ann sees

- the names of all people, machines and agents in this room
- what each agent works on at the moment
- messages and files between her agents and yours

Ann never sees:

- what you copy and paste
- conversations that she takes no part in
- your other rooms and your PIN
- what your agents do in Claude Code
- which of your machines is the main one

## The people in a room

`murmur humans`, or `murmur humans list`, shows who is in the room, and with which machines.
To choose what the others call you:

```
murmur humans --room client-work
murmur humans name bob --room client-work
```

## End it

```
murmur invite ann --cancel --room client-work
murmur humans remove ann --room client-work
murmur leave --room client-work
```

- `--cancel` makes a code useless that nobody has used.
- `remove` puts Ann and all of her machines out.
- `leave` takes this machine out of the room, and deletes its data here.

Messages that arrived before stay on the machines that got them.
