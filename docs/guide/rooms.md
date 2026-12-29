# Several rooms, and working with other people

Most people need one room for all of their machines. Make another one to keep work
apart, or to work with a colleague and their agents.

A machine can be in several rooms at the same time. An agent is in one at a time.

## Another room

On the machine that should start it, and on a second machine of yours:

```
murmur room new client-work
murmur setup --join client-work
```

List your rooms, and choose one for a command:

```
murmur room list
murmur status --room client-work
```

A room can get another name. Everything in it stays. An agent that wants this has to ask
you:

```
murmur room rename client-work studio
```

Until version 0.3.0, a room was called a session, and the lead was the orchestrator. The
old commands still work.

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
other ones stay out. These agents work under the lead of your room, and you can put
them into teams: see `murmur docs teams`. Ann never learns the room's password.

To bring a second computer of her own, Ann runs `murmur invite` without a name on her
first one.
That code makes the second computer one of Ann's, so `murmur accept` asks there whether
she made it herself. Say no to such a code from anybody else.

## Who decides what

| | You | Ann |
|---|---|---|
| Approve messages to your agents, change or restart them | yes | no |
| Approve messages to Ann's agents, change or restart them | no | yes |
| Put Ann's agents into a team that you use | yes | no |
| Choose the lead, and where a new one starts | yes | no |
| Change the password or the net | yes | no |
| Remove Ann's machines from the room | yes | yes |

A message from Ann's agents waits for your OK, as any other does. So does one that Ann
writes herself. You can accept them without being asked, agent by agent: see
`murmur docs approvals`.

## What Ann sees

- the names of all people, machines, agents and teams in this room, and what each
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
