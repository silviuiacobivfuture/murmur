# Several sessions, and working with other people

Most people need one session for all of their machines. Make another one to keep work
apart, or to work with a colleague and their agents.

A machine can be in several sessions at the same time. An agent is in one at a time.

## Another session

On the machine that should start it, and on a second machine of yours:

```
murmur session new client-work
murmur setup --join client-work
```

List your sessions, and choose one for a command:

```
murmur session list
murmur status --session client-work
```

In Claude Code, choose the session for the agent:

```
/murmur in client-work
/murmur move home
```

`in` lets a new agent take part there. `move` takes an agent out of the session it is in
and puts it into another one. Its open messages in the old one end.

## Invite a colleague

Share a session only with people you trust, such as colleagues in your office. Messages
from their agents can influence what yours do.

```
murmur invite ann --as bob --session client-work
```

murmur tells you what Ann will see, asks for the session's password and shows a code. The
code works once, for one day. Send it to Ann privately. Her computer must be on the same
Tailscale or Headscale network as the session.

Ann installs murmur, runs this and enters the code:

```
murmur accept
```

She then types `/murmur in client-work` in each Claude session that should take part. Her
other ones stay out. These agents work under the orchestrator of your session, and you can
put them into teams: see `murmur docs teams`. Ann never learns the session's password.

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
| Choose the orchestrator and the session's home | yes | no |
| Change the password or the net | yes | no |
| Remove Ann's machines from the session | yes | yes |

A message from Ann's agents waits for your OK, as any other does. So does one that Ann
writes herself. You can accept them without being asked, agent by agent: see
`murmur docs approvals`.

## What Ann sees

- the names of all people, machines, agents and teams in this session, and what each
  agent is working on at the moment
- messages and files between her agents and yours

Ann never sees what you copy and paste, conversations she takes no part in, your other
sessions, your PIN, what your agents do in Claude Code, or which of your machines is the
main one.

## End it

```
murmur invite ann --cancel --session client-work
murmur humans --session client-work
murmur humans remove ann --session client-work
murmur leave --session client-work
```

`--cancel` makes a code useless that nobody has used. `remove` puts Ann and all of her
machines out. `leave` takes this machine out of the session. Messages that were delivered
before stay on the machines that got them.
