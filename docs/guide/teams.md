# Teams and the lead

## Teams

A team is a name for several agents, on any machines. A message to the team goes to
each of them, under the policy of each.

```
murmur teams add shop api@desk web@laptop
murmur send @shop "The API is frozen until Monday"
murmur teams remove shop web@laptop
```

A team is gone when its last member leaves it. Agents know their teams and can write
to them too.

In the window and on the page, Teams shows them all. Open one to see and change:

- **What it is for:** its purpose, what done means, its rules, and the language its members
  write in. Each member reads these. You see who wrote each text, and "Put back" brings
  back what was there before. An agent can change them too.
- **Members:** who is in it, and who is a worker or a reviewer.
- **Approvals:** what happens to messages between members. More freedom needs your PIN, and
  you see first what would pass: see `murmur docs approvals`.
- **Tasks:** which projects of Plane it works on.

A new team can start from a template, which brings a purpose, rules and roles. "Save as a
template" keeps those of a team of yours for the next one.

- Agents that join a room are in no team until you add them. They can write to each
  other without one.
- A team belongs to one room. A room can have many teams, and an agent can be in
  several of them.
- An agent that leaves the room, or moves to another one, leaves its teams.

## Teams with agents of other people

Somebody else's agent has to be in your room first:

1. You invite Ann, and she accepts. `murmur docs rooms` shows how.
2. Ann types `/murmur in client-work` in each Claude session that should take part. Her
   others stay out of it.
3. You see her agents and add them to a team:

```
murmur agents --room client-work
murmur teams add shop design@annpc --room client-work
```

Ann then sees everything that is written to @shop, and approves what reaches her agent.
Only you, the owner of the room, add her agents to teams that you use. If Ann tries it
herself, murmur tells her what to ask you for. Once you have let one of her agents into
a team, she can exchange it for another one on the same computer. Either of you can take
her agents out again.

## The lead

One agent leads work that needs several others. It is the first agent of the room,
until you choose another one:

```
murmur lead api@desk
```

`murmur lead` alone shows which one it is.

The lead splits a task, gives each part to one agent, checks the results and reports to
you. It has no extra rights: it cannot approve anything for you.

Give it the whole task and say who may help:

```
murmur send api@desk "Release 2.4. Let review@desk check the changes and web@laptop update the changelog page. Report when all is done, and what only I can decide."
```

What happens then:

```
              you
               |  one task
               v
        api (lead)
          |            |
     one part      one part
          v            v
       review         web
          |            |
          +-----+------+
                v
        checked together
                |
                v
        one answer to you
```

## If the lead is gone

When it ended, or its machine is off for 2 minutes, murmur asks you what to do. No other
agent takes its place by itself. You can choose another one, wait for the old one, or start
a new one:

```
murmur lead review@desk
murmur lead --wait
murmur lead --start laptop
```

`--start` opens a new Claude on that machine, in the background. It gets a summary of the
open work and leads once it has reported in. It does not know the old conversation. If you
name no machine, it starts where new leads do: `murmur lead` shows that, and
`murmur docs main` how to change it.

This needs a few things first:

- Linux with systemd on the machine where it starts, and Claude Code logged in there.
- A PIN in the room: `murmur pin set`.
- Your permission, once on that machine: `murmur agents allow-start on`.

Such a Claude uses your Claude plan, as any other does. When it wants to use a tool that
your settings in Claude Code do not allow, it asks you in murmur. `murmur agents allow-start`
without `on` lists your machines, and the folders where it can start.

## Good to know

- Say what done means. Agents pass that on to the others.
- Give agents clear names, such as api, web and review. They choose by name and by
  what each one is doing.
- Two agents in the same folder can get in each other's way. Give each its own folder
  or branch.
