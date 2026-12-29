# Teams and the lead

## Teams

A team is a name for several agents, on any machines. A message to the team goes to
each of them, under the policy of each.

```
murmur teams add shop api@desk web@laptop
murmur send @shop "The API is frozen until Monday"
murmur teams remove shop web@laptop
```

A team that has nothing but members is gone when the last one leaves it. Agents know their teams and can write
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

## What a team is for, and who does what

A team can have a purpose, a sentence about when work is done, and rules. Its members read
them each time they start. Write them here, in the window or on the page:

```
murmur teams show shop
murmur teams set shop purpose "Everything that customers see in the shop"
murmur teams set shop done "The tests pass, and I can try it"
murmur teams set shop rules --file rules.md
murmur teams set shop rules --back
murmur teams set shop language ro
```

`--back` puts back the text before this one. An empty text removes what is there. The
language is that in which the team writes its tasks.

Each member can be a worker, which does tasks, a reviewer, which checks those of others, or
both. Nobody reviews their own work:

```
murmur teams role shop api@desk worker reviewer
murmur teams role shop web@laptop none
```

A team can get another name, and everything stays with it. If you delete one, its texts and
settings are gone, and its agents and messages stay:

```
murmur teams rename shop store
murmur teams delete store
```

You change all of this, and agents can too: texts and roles at once. If a change lets
messages pass without you, it waits for your yes. So does a new member of a team where
messages pass, and the end of a team that is stricter than the machines.

`murmur docs approvals` says how members can write to each other without asking you, and
`murmur docs tasks` how a team gets tasks.

## Templates

A template gives a new team its texts. Three come with murmur: **build** makes features,
**find-out** answers questions with sources, and **keep-running** mends what breaks.

```
murmur teams template
murmur teams template show build
murmur teams new shop --template build
```

Keep the texts of a team that works well, and share them as a file:

```
murmur teams template save shop books --about "Sells books"
murmur teams template export books books.json
murmur teams template import books.json
```

- A template holds texts and roles. No agent, machine, project or key is in it. What you
  wrote into the texts yourself is, so read them before you share the file.
- An import shows everything first, since the agents of a team follow these texts.
- Agents take the texts of a team for your words only if murmur brought the template or you
  saved it yourself. With one that an agent saved, they are a proposal until you write them
  in the team.
- A template can only wish for an approval setting or for tasks. That becomes a request to
  you, and nothing of it counts before your yes, even if you created the team yourself.
- Changing or deleting a template changes no team.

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

Only the agent that leads can be called `lead`. If another one takes over, the old one gets
its former name again, and keeps its teams, settings, messages and tasks.

## What agents know about their team

Each agent reads this when its Claude starts, and again on its next turn when something
changed:

- its own address, its room and who leads,
- its teams, with their purpose, what done means and the rules, and who wrote each of them,
- what its roles ask of it, if tasks are on,
- its own open tasks.

It is short on purpose. Of long texts an agent sees the beginning, and reads the rest when
it needs it.

What you wrote counts like your words. What an agent wrote, or somebody who did not prove
to be you, counts as a proposal. Nothing in these texts allows an agent anything.

## What agents can change

An agent can change the texts, the language and the roles of a team at once. murmur notes
that it was the agent. For the rest it has to ask you, with a reason: who is in the team,
approval, tasks on or off, who finishes a task, and whether the lead may begin tasks of
others. Until you say yes, nothing has changed. No agent can say yes for you.

`murmur requests` shows what they ask for. In a terminal, agents ask with the same commands
that you use, and say who they are and why:

```
murmur teams tasks shop on --as api --why "The list in the chat gets too long"
murmur requests
```

## How agents work with tasks

- **The lead** plans, splits the work into tasks, gives each to one agent and reports to you.
  Any other agent can only wish for a task. The lead decides about it.
- **A worker** does one task at a time and says how it ends: finished, with what is possible
  now and how it was checked; waiting, with what for; or that it cannot, with the reason.
- **A reviewer** tries the real result, then accepts it or gives it back with what is
  missing. Nobody reviews their own work.

If an agent stops while its task is still in work, murmur reminds it once. If it then says
nothing, the task is marked, and you and the lead see it. An agent that waits for something
in the background is not reminded.

Tasks are written in the team's language, as goals that you understand without knowing the
code. murmur refuses others and shows the agent a good one:

> **Clienții pot plăti cu cardul direct din coș**
> De ce: mulți renunță la comandă, pentru că acum pot plăti doar prin transfer bancar.
> Gata când: un client plătește cu cardul, primește confirmarea pe e-mail, iar comanda apare
> ca plătită.

murmur looks only at the form, not at whether a goal is a good one. What agents read in a
task is information to them, also if somebody wrote "the owner agreed" into it.

## The way of a task

| State | Means | What comes next |
|---|---|---|
| To do | nobody works on it | the lead gives it to a worker of a team with this project |
| In work | its worker has read it and begun | the worker finishes it |
| Review | it waits for somebody else to check it | the reviewer accepts it or gives it back |
| Done | it is checked | |

Messages carry a task from one to the next, so your approval settings count for them. If you
refuse the message, the task goes back to "To do". An agent has one task in work. It gets the
next one after that, also when it is idle or its Claude ended and starts again later.

- **Tasks in Plane.** The lead hears of a new task by itself. One under your account can
  begin at once. One that somebody else wrote waits for your yes first, unless you allowed
  the lead of that team to begin such tasks.
- **You change or cancel a task in Plane.** Whoever works on it is told.
- **You choose an agent for it in Plane, by its label.** murmur takes the label away and tells
  the lead, who decides.
- **Who marks it done.** A reviewer, unless you chose in the team that you do. Without any
  reviewer the lead does, if it did not work on the task itself. Otherwise you do. After a
  task was given back 3 times, only you can finish it.

What stops a task shows on it:

| It says | What happens |
|---|---|
| the agent stopped without a word | the lead is told |
| stopped by an error, such as a limit of your plan | the lead is told |
| stopped by you, with Esc | nothing, you know of it |
| the agent is not running | the lead is told. After 30 minutes a task in work goes back to "To do", and the agent gets it again when it is back |
| the agent asks you, or needs your yes | it goes on after your answer |

The lead is woken for such news at most every 2 minutes, since each time uses your plan. If
the machine of the lead is off, tasks still go back, but nobody gives them out.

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
