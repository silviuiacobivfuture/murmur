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
