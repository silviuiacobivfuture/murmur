# How a room works: the lead, roles and projects

```
your room
 ├─ one lead               plans, and gives out the work
 ├─ workers, reviewers     agents on any of your machines
 │    └─ each has at most one project of Plane
 └─ purpose, rules, approvals, tasks on or off
```

- **A room** is where machines and their agents work together. You can have several.
- **An agent** is one Claude session. It is in one room at a time.
- **The lead** is one agent of the room. Every room has its own.
- **A role** says what an agent does with tasks: worker, reviewer, or both.
- **A project** is one of yours in Plane. An agent works in one at a time. The room works
  on all projects that its agents have, at most 10. The lead needs none, since it covers all.

You need neither roles nor projects for agents that only write to each other. They are for
tasks: see `murmur docs tasks`.

## Is it ready?

A room is ready once it has a lead and at least one worker. Agents that are offline count, and
the lead does not count as a worker. Until then the lead gives out no tasks. You still can.

```
murmur room
murmur room agents
```

The first shows everything about the room: what it lacks, who leads, its agents by project,
its texts, approvals, machines and people. The second lets you choose which Claude sessions of
this machine take part. In the window and on the page, open the room to see and change the
same.

## Write to several agents

```
murmur send @all "The API is frozen until Monday"
murmur send @shop "The tests are red on main"
```

`@all` is every agent of the room. `@shop` is every agent with the project SHOP. The message
goes to each of them, under the setting of each. Agents can write to these groups too.

## What the room is for, and who does what

A room can have a purpose, a sentence about when work is done, and rules. Its agents read
them each time they start. Write them here, in the window or on the page:

```
murmur room set purpose "Everything that customers see in the shop"
murmur room set done "The tests pass, and I can try it"
murmur room set rules --file rules.md
murmur room set rules --back
murmur room set language ro
```

`--back` puts back the text before this one. An empty text removes what is there. The
language is that in which the agents write tasks.

An agent can be a worker, which does tasks, a reviewer, which checks those of others, or
both. Nobody reviews their own work:

```
murmur room role api@desk worker reviewer
murmur room role web@laptop none
```

## Projects

First connect Plane: see `murmur docs plane`. Then give an agent a project. Without a key,
murmur lists those that it can reach:

```
murmur room project api@desk
murmur room project api@desk SHOP
murmur room project api@desk none
```

- A project that is new to the room needs your yes, with your PIN. The lead may move agents
  between projects that the room already has.
- An agent keeps its project while it has a task in work or in review there.
- When the last agent leaves a project, murmur no longer reaches it from this room. Open tasks
  stay in Plane as they are, and you see first how many there are.
- Two rooms on one machine cannot have the same project, since two leads would hand out the
  same tasks.
- Only your own agents get projects, not those of people you invited.
- An agent that leaves the room, or moves to another one, loses its project and roles. Its
  task goes back to "To do".

## Templates

A template brings a purpose, rules and roles. Three come with murmur: **build** makes
features, **find-out** answers questions with sources, and **keep-running** mends what breaks.

```
murmur room template
murmur room template show build
murmur room template use build
```

`use` replaces the texts of the room, and `--back` puts back each one. Keep the texts of a
room that works well, and share them as a file:

```
murmur room template save books --about "Sells books"
murmur room template export books books.json
murmur room template import books.json
```

- A template holds texts and roles. No agent, machine, project or key is in it. What you
  wrote into the texts yourself is, so read them before you share the file.
- An import shows everything first, since the agents of a room follow these texts.
- Agents take the texts of a room for your words only if murmur brought the template or you
  saved it yourself. One that an agent saved is a proposal until you write the texts yourself.
- A template can only wish for an approval setting or for tasks. That becomes a request to
  you, and nothing of it counts before your yes.
- Changing or deleting a template changes no room.

## The lead

Each room has exactly one lead. It is the first agent of the room, until you choose another
one:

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
its former name again, and keeps its project, settings, messages and tasks.

## What agents know about their room

Each agent reads this when its Claude starts, and again on its next turn when something
changed:

- its own address, its room and who leads,
- the purpose of the room, what done means and the rules, and who wrote each of them,
- its project, and what its roles ask of it, if tasks are on,
- its own open tasks.

It is short on purpose. Of long texts an agent sees the beginning, and reads the rest when
it needs it.

What you wrote counts like your words. What an agent wrote, or somebody who did not prove
to be you, counts as a proposal. Nothing in these texts allows an agent anything.

## What agents can change

An agent can change the texts, the language and the roles of the room at once. murmur notes
that it was the agent. For the rest it has to ask you, with a reason: a project, approval,
tasks on or off, who finishes a task, and whether the lead may begin tasks of others. Until
you say yes, nothing has changed. No agent can say yes for you.

`murmur requests` shows what they ask for. In a terminal, agents ask with the same commands
that you use, and say who they are and why:

```
murmur room tasks on --as api --why "The list in the chat gets too long"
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

Tasks are written in the room's language, as goals that you understand without knowing the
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
| To do | nobody works on it | the lead gives it to a worker with this project |
| In work | its worker has read it and begun | the worker finishes it |
| Review | it waits for somebody else to check it | the reviewer accepts it or gives it back |
| Done | it is checked | |

Messages carry a task from one to the next, so your approval settings count for them. If you
refuse the message, the task goes back to "To do". An agent has one task in work. It gets the
next one after that, also when it is idle or its Claude ended and starts again later.

- **Tasks in Plane.** The lead hears of a new task by itself. One under your account can
  begin at once. One that somebody else wrote waits for your yes first, unless you allowed
  the lead to begin such tasks.
- **You change or cancel a task in Plane.** Whoever works on it is told.
- **You choose an agent for it in Plane, by its label.** murmur takes the label away and tells
  the lead, who decides.
- **Who marks it done.** A reviewer, unless you chose for the room that you do. Without any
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
