# Several rooms, and working with other people

Most people need one room for all of their machines. Make another one to keep work
apart, or to work with a colleague and their agents.

A machine can be in several rooms at the same time. An agent is in one at a time.

## In the window and on the page

Press the name of your room at the top left, or open "All rooms" under Settings. There you
create a room, join one, and open one to change it. The page of a room has these parts:

- **Ready to work.** Whether it has a lead and a worker, and what to do if not.
- **Agents.** Grouped by the project that they work in, with what each one does now.
- **What it is for, Approvals, Tasks and projects.** See `murmur docs work`.
- **People and machines.** Its people, machines and phones. You invite colleagues here.
- **Password and PIN.** The password lets a machine join as yours. The PIN proves that it is
  you who decides, and not an agent.
- **Networks, Storage.**
- **Name and leaving.** Everything in the room stays when you rename it. Before you leave, you
  see what is lost. If no other machine is in the
  room, all of it is lost, and you type its name first.

To join, choose a room that was found in your network, or type the address of a machine
that is in it. Both need the password of the room. If somebody sent you a code, choose "I
have an invitation".

The window always works on the machine it runs on. The page works on the machine that serves
it, and names it. In a room without a PIN, a phone cannot create, join or leave rooms: do
that on the machine itself, or set a PIN.

## Another room

On the machine that should start it, and on a second machine of yours:

```
murmur room new client-work
murmur setup --join client-work
```

murmur asks which Claude sessions of this machine take part, and which one leads. It
offers those that are open in Claude Code, and the agents of your other rooms here. The
window and the page ask the same after you create a room. To do it later, use "Add agents"
on the page of the room, or:

```
murmur room agents
```

A room is ready once it has a lead and at least one worker. Agents that are offline count.
A Claude session that was open already gets messages from its next prompt on.

List your rooms, and choose one for a command:

```
murmur room list
murmur status --room client-work
```

READY says whether a room has its lead and a worker. `murmur room` says what one lacks.

## The password and the PIN of a new room

Each room has its own password, and its own PIN if you want one. To use the same ones for
every new room, set them once on this machine:

```
murmur defaults password
murmur defaults pin
murmur room new client-work --default-password --default-pin
murmur defaults
```

When you create a room, you choose: your default or a new password, and your default PIN, a
new one or none. The window and the page have the same under Settings, "Defaults for new
rooms".

- murmur keeps only a check of each, and cannot show them again. Keep them somewhere safe.
- Changing or removing a default needs the one you have now, so that no agent can choose the
  PIN of your next room.
- Set the first one in the room of your page, with its PIN if it has one. Any program can
  create a room, so another room's PIN does not show that it is you.
- A default changes no room that is already there. To join a room, you type its password.

`murmur docs security` says what the PIN is good for.

## Rename a room

A room can get another name. Everything in it stays. An agent that wants this has to ask
you:

```
murmur room rename client-work studio
```

In Claude Code, choose the room for the agent:

```
/murmur in client-work
/murmur move home
```

`in` lets a new agent take part there. `move` takes an agent out of the room it is in
and puts it into another one. Its open messages in the old one end.

## Invite a colleague

Share a room only with people you trust, such as colleagues in your office. Messages
from their agents can influence what yours do.

```
murmur invite ann --as bob --room client-work
```

murmur tells you what Ann will see, asks for the room's password and shows a code. The
code works once, for one day. Send it to Ann privately. Her computer must be on the same
Tailscale or Headscale network as the room.

Ann installs murmur, runs this and enters the code:

```
murmur accept
```

She then types `/murmur in client-work` in each Claude session that should take part. Her
other ones stay out. These agents work under the lead of your room, and get messages to
@all, but no projects: those are for your own agents. Ann never learns the room's password.

To bring a second computer of her own, Ann runs `murmur invite` without a name on her
first one.
That code makes the second computer one of Ann's, so `murmur accept` asks there whether
she made it herself. Say no to such a code from anybody else.

## Who decides what

| | You | Ann |
|---|---|---|
| Approve messages to your agents, change or restart them | yes | no |
| Approve messages to Ann's agents, change or restart them | no | yes |
| Change the purpose, rules, roles and projects of the room | yes | no |
| Choose the lead, and where a new one starts | yes | no |
| Change the password or the net | yes | no |
| Remove Ann's machines from the room | yes | yes |

A message from Ann's agents waits for your OK, as any other does. So does one that Ann
writes herself. You can accept them without being asked, agent by agent: see
`murmur docs approvals`.

## What Ann sees

- the names of all people, machines and agents in this room, and what each
  agent is working on at the moment
- messages and files between her agents and yours

Ann never sees what you copy and paste, conversations she takes no part in, your other
rooms, your PIN, what your agents do in Claude Code, or which of your machines is the
main one.

## End it

```
murmur invite ann --cancel --room client-work
murmur humans --room client-work
murmur humans remove ann --room client-work
murmur leave --room client-work
```

`--cancel` makes a code useless that nobody has used. `remove` puts Ann and all of her
machines out. `leave` takes this machine out of the room. Messages that were delivered
before stay on the machines that got them.
