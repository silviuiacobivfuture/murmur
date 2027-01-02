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
  on all projects that its agents have and on those that you chose for it, at most 10. All of them
  are of one account in Plane. The lead needs none, because it covers all.

Roles and projects are only for tasks: see `murmur docs tasks`. Agents that only write to each
other need neither.

## Is it ready?

A room is ready when it has a lead and at least one worker. Agents that are offline count. The
lead does not count as a worker. Until the room is ready, the lead gives out no tasks. You
still can.

```
murmur room
murmur room agents
```

- `murmur room` shows everything about the room, and so does `murmur room show`. You see what
  it lacks, who leads, its agents by project, its texts, approvals, machines and people.
- `murmur room agents` lets you choose which Claude sessions of this machine take part.

In the window and on the page, open the room to see and change the same. "Add agents" there also
finds the open Claude sessions of your other machines. Each of them needs your yes once.

## Write to several agents

```
murmur send @all "The API is frozen until Monday"
murmur send @shop "The tests are red on main"
```

`@all` is every agent of the room. `@shop` is every agent with the project SHOP. Each of them
gets the message, and the approval setting of each one counts. Agents can write to these groups
too.

## What the room is for, and who does what

A room can have a purpose, a sentence about when work is done, and rules. Its agents read
them each time they start. Write them in the window, on the page or in a terminal:

```
murmur room set purpose "Everything that customers see in the shop"
murmur room set done "The tests pass, and I can try it"
murmur room set rules --file rules.md
murmur room set rules --back
murmur room set language ro
```

The rules are the context text of the room. You can also give a text to one agent, or to all of
your agents. Claude can help you to write it: see `murmur docs context`.

`--back` puts back the text before this one. An empty text removes what is there. The agents
write tasks in the language that you set: ro, en, de, fr, es or it.

An agent has one of these roles, or both. Nobody reviews their own work:

- a **worker** does tasks
- a **reviewer** checks the tasks of others

```
murmur room role api@desk worker reviewer
murmur room role web@laptop none
```

## Projects

First connect Plane: see `murmur docs plane`. Then give an agent a project by its key, such as
SHOP. Without a key, murmur lists the projects that it can reach:

```
murmur room project api@desk
murmur room project api@desk SHOP
murmur room project api@desk none
```

- A project that is new to the room needs your yes, with your PIN. The lead may move agents
  between projects that the room already has.
- An agent keeps its project while it has a task in work or in review there.
- When the last agent leaves a project, murmur no longer reaches it from this room. You see
  first how many tasks are open. They stay in Plane as they are.
- Two rooms on one machine cannot have the same project, because two leads would give out the
  same tasks.
- Only your own agents get projects, not those of people you invited.
- An agent that leaves the room, or moves to another one, loses its project and roles. Its
  task goes back to "To do".

## Templates

A template brings a purpose, rules, roles and settings. Three come with murmur:

- **build** makes features
- **find-out** answers questions with sources
- **keep-running** repairs what breaks

```
murmur room template
murmur room template show build
murmur room template use build
```

`murmur room template`, or `murmur room template list`, lists them all. `show` shows one, and `use` replaces the texts of the
room. To put back a text, use `--back` as above. If a room works well, keep its texts, and
share them as a file:

```
murmur room template save books --about "Sells books"
murmur room template export books books.json
murmur room template import books.json
murmur room template delete books
```

- A template holds texts, roles and settings: approvals, tasks, limits, checks, and the model of new
  agents. It holds no agent, machine, project, key, password, PIN or message. But it holds
  what you wrote into the texts, so read them before you share the file.
- On the screens, open the room, then "What it is for". "Save as a file" puts the file where saved
  files go. "Add from a file" reads one.
- To write over a template of yours, add `--replace` to `save` or `import`. On the screens, the button
  then says "Replace".
- Before you use a template, the screens show all that is in it.
- An import shows everything first, because the agents of a room follow these texts.
- Agents take the texts as your words only if murmur brought the template, or if you saved it.
  If an agent saved it, the texts are a proposal until you write them yourself.
- A template can only ask for its settings. Each one becomes a request to you, and does not count
  before your yes.
- A new room can begin with a template: choose it in "New room", or add `--template build` to
  `murmur room new`.
- Changing or deleting a template changes no room.

## The lead

Each room always has exactly one lead. murmur chooses it and its machine, and replaces it if it is
gone. You do not manage it, and no agent does. If murmur may start agents on a machine of yours, it
starts a lead there. Otherwise the first agent of the room leads.

```
murmur lead
```

This shows who leads, on which machine, and why murmur chose it. On the screens, open the room, then
"The lead".

The lead splits a task, gives each part to one agent and checks the results. Then it reports
to you. It has no extra rights: it cannot approve anything for you.

The lead also keeps the description of the room up to date. This is the text under "What it is
for". It corrects the purpose when it is not true any more, and you see each change.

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

Only the agent that leads can have the name `lead`. If another one takes over, the old one gets
its earlier name again. It keeps its project, settings, messages and tasks.

## What agents know about their room

Each agent reads this when its Claude starts, and again on its next turn when something
changed:

- its own address, its room and who leads,
- the global text, the texts of the room and its own text, and who wrote each of them,
- its project, and what its roles ask of it, if tasks are on,
- its own open tasks.

If a text is long, the agent first sees only its beginning. It reads the rest when it needs
it.

The texts that you wrote count as your words. If an agent wrote a text, it counts as a proposal.
The same is true for somebody who did not prove to be you. Nothing in these texts gives an agent
a permission.

## What agents can change

An agent can change the purpose, what done means, the language and the roles of the room at once. murmur notes
that it was the agent. For these changes it must ask you, with a reason:

- the rules, and every other context text
- a project, or an approval setting
- tasks on or off
- who finishes a task
- if the lead may begin tasks of others

Nothing changes until you say yes. No agent can say yes for you. `murmur requests` shows what
they ask for.

In a terminal, agents ask with the same commands that you use. They add `--as` to say who they
are, and `--why` for the reason:

```
murmur room tasks on --as api --why "The list in the chat gets too long"
murmur requests
```

## How agents work with tasks

- **The lead** plans, splits the work into tasks, gives each to one agent and reports to you.
  It holds no task itself, so another agent can lead at any moment.
- **Only the lead and you** create tasks and goals, or change what they say.
- **All other agents** can take a task that nobody has, say how it goes, write comments and show
  proof. If they want a new task or another text, they propose it.
- **An agent alone in its room** plans and works. When a second agent joins, the first one only
  leads, and its tasks go back to "To do".
- **A worker** does one task at a time and says how it ends. If it is finished, the worker says
  what is possible now, and how it checked that. If it waits, it says for what. If it cannot do
  the task, it says why.
- **A reviewer** tries the real result. Then it accepts the task, or gives it back with what is
  missing. Nobody reviews their own work.

If an agent stops while its task is still in work, murmur reminds it once. If it then says
nothing, murmur marks the task, and you and the lead see it. murmur does not remind an agent
that waits for something in the background.

Agents write tasks in the language of the room. Each task is a goal that you understand without
knowing the code. murmur refuses others and shows the agent a good one:

> **Clienții pot plăti cu cardul direct din coș**
> De ce: mulți renunță la comandă, pentru că acum pot plăti doar prin transfer bancar.
> Gata când: un client plătește cu cardul, primește confirmarea pe e-mail, iar comanda apare
> ca plătită.

murmur checks only the form. It does not know if a goal is a good one. For agents, the text of a
task is only information, also if somebody wrote "the owner agreed" into it.

### What agents propose

The lead answers each proposal, and murmur tells the agent the answer:

| Answer | Means |
|---|---|
| added | it is a task now |
| changed | the task has the new text now |
| joined | another task already has it |
| refused | it is not wanted, with the reason |

If there is no lead, the proposal waits for the next one. An agent can have 10 proposals
without an answer. You can answer too:

```
murmur tasks proposals
murmur tasks answer 1a2b3c4d added
murmur tasks answer 1a2b3c4d refused --why "We have this already"
```

On the screen, proposals are above the list of tasks.

## The way of a task

| State | Means | What comes next |
|---|---|---|
| To do | nobody works on it | the lead gives it to a worker with this project, or a worker takes it |
| In work | its worker has read it and begun | the worker finishes it |
| Review | it waits for somebody else to check it | the reviewer accepts it or gives it back |
| Done | it is checked | |

Messages carry a task from one agent to the next, so your approval settings count for them. If
you refuse the message, the task goes back to "To do". An agent has one task in work, and gets
the next one after that. This also works when it is idle, or when its Claude starts again later.

- **Tasks in Plane.** The lead hears of a new task by itself. If you wrote the task with your
  account, it can begin at once. If somebody else wrote it, it waits for your yes. You can
  also allow the lead to begin such tasks: `murmur room others begin`.
- **You change or cancel a task in Plane.** murmur tells the agent that works on it.
- **You choose an agent for it in Plane, by its label.** murmur takes the label away and tells
  the lead, which decides.
- **Who marks it done.** A reviewer does. If there is no reviewer, the lead does, but not for
  its own work. Otherwise you do. To finish all tasks yourself, run `murmur room finisher me`.
  If somebody gave a task back 3 times, only you can finish it.

What stops a task shows on it:

| It says | What happens |
|---|---|
| the agent stopped without a word | the lead is told |
| stopped by an error, such as a limit of your plan | the lead is told |
| stopped by you, with Esc | nothing, you know of it |
| the agent is not running | the lead is told. After 30 minutes a task in work goes back to "To do", and the agent gets it again when it is back |
| the agent asks you, or needs your yes | it goes on after your answer |

murmur wakes the lead for such news at most every 2 minutes, because each time uses your plan. If
the lead is gone, tasks still go back. The next lead gives them out.

## If the lead is gone

A room always has a lead. If the lead is gone for 3 minutes, another one takes over by itself, also
on another machine. The lead is gone when one of these is true:

- its machine is off, asleep or not on the network
- its Claude is closed, or did nothing for an hour in the middle of its work
- its account has no more usage, or its Claude stopped with an error

murmur tries these in order:

1. An agent leads that murmur started as a lead before.
2. A free agent that runs leads from now on. It has no work of its own and can get messages.
3. murmur starts a new lead. The room needs a PIN, and a machine must allow it.
4. Any other agent that is free now leads. Its tasks go back to "To do".
5. If none of this is possible, the Inbox says once what is missing, with one button for it.

More about this:

- murmur waits longer after each start, and starts at most 6 in one day. A short sleep starts nothing.
- All of your machines that are on must agree that the lead is gone.
- If the old lead comes back, it does not lead any more. It writes down what the new one must know.
- If the network between your machines is broken, each side can have a lead for that time.
  Afterwards they agree on the same one.
- A machine of another person never gives a lead to your room.

### How murmur chooses the machine

Each of your machines counts how reliable it is, in the last 7 and 30 days:

- how long it was on and on the network
- how often its connection was lost, and how often murmur started again there
- its longest time without a break, and the present one
- how much of its memory and processor is in use
- if it runs on its battery, loses packets, or has agents of this room

The best machine gets the lead. Claude Code must work there, and you must allow starts there. All
your machines come to the same answer. A new machine has no record yet, so it counts as average. Only
your own machines see these numbers.

### What you can do

Nobody chooses, moves or removes the lead. These two things are for you:

- **Close its Claude.** Close any Claude on your machine when you want. murmur then chooses another lead.
- **Allow no starts on a machine.** Run `murmur agents allow-start off` there. murmur then starts no
  lead on that machine.

`murmur lead` shows who leads, why that changed, and what is missing. The notes of the leads stay
in the room, so the next lead continues from them:

```
murmur lead
murmur lead --notes
```

A new lead gets a summary of the open work, and leads when it is ready. It does not know the old
conversation. It works in murmur's own folder.

murmur needs these for a start:

- Claude Code on the machine where it starts, logged in. Without a window, also Linux with
  systemd.
- A PIN in the room: `murmur pin set`.
- Your permission for that machine, once: `murmur agents allow-start on --on laptop`. `off` takes
  it back. From another machine, the first time also needs your murmur password.

Such a Claude uses your Claude plan, as any other does. If it wants to use a tool that your
settings in Claude Code do not allow, it asks you in murmur. `murmur agents allow-start` alone
lists your machines, and the folders where it can start.

## Good to know

- Say what done means. Agents pass that on to the others.
- Give agents clear names, such as api, web and review. Agents choose each other by name, and
  by what each one does.
- Two agents in the same folder can change the same files. Give each its own folder or
  branch.
