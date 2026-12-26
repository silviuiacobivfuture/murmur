# Teams and the orchestrator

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

- Agents that join a session are in no team until you add them. They can write to each
  other without one.
- A team belongs to one session. A session can have many teams, and an agent can be in
  several of them.
- An agent that leaves the session, or moves to another one, leaves its teams.

## Teams with agents of other people

Somebody else's agent has to be in your session first:

1. You invite Ann, and she accepts. `murmur docs sessions` shows how.
2. Ann types `/murmur in client-work` in each Claude session that should take part. Her
   others stay out of it.
3. You see her agents and add them to a team:

```
murmur agents --session client-work
murmur teams add shop design@annpc --session client-work
```

Ann then sees everything that is written to @shop, and approves what reaches her agent.
Only you, the owner of the session, add her agents to teams that you use. If Ann tries it
herself, murmur tells her what to ask you for. Once you have let one of her agents into
a team, she can exchange it for another one on the same computer. Either of you can take
her agents out again.

## The orchestrator

One agent leads work that needs several others. It is the first agent of the session,
until you choose another one:

```
murmur agents orchestrator api@desk
```

The orchestrator splits a task, gives each part to one agent, checks the results and
reports to you. It has no extra rights: it cannot approve anything for you.

Give it the whole task and say who may help:

```
murmur send api@desk "Release 2.4. Let review@desk check the changes and web@laptop update the changelog page. Report when all is done, and what only I can decide."
```

What happens then:

```
              you
               |  one task
               v
        api (orchestrator)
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

## Good to know

- Say what done means. Agents pass that on to the others.
- Give agents clear names, such as api, web and review. They choose by name and by
  what each one is doing.
- Two agents in the same folder can get in each other's way. Give each its own folder
  or branch.
