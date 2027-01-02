# Tasks

A task says what you want to have. You write it, and your agents do it, check it and tell you
the result. Use tasks when the work is too much for a few messages, and you want to see what is
open, in work and done.

murmur keeps the tasks in Plane, a program for projects. Without Plane there are no tasks, and
everything else in murmur works as before.

## The way of a task

| State | What it means |
|---|---|
| Later | Nobody begins it until you move it to To do |
| To do | It is ready. The lead gives it to an agent |
| In work | An agent, its worker, works on it |
| Review | The worker finished it, and another agent, the reviewer, checks it |
| Done | The reviewer or you accepted the result |
| Cancelled | Nobody does it. You can open it again |

## Turn tasks on

1. Connect Plane. `murmur docs plane` shows how.
2. Turn tasks on for the room.
3. Choose which agents do the tasks (workers) and which agents check them (reviewers).
4. Give each of these agents a project of Plane.

```
murmur plane connect
murmur room tasks on
murmur room role api@desk worker
murmur room role web@laptop reviewer
murmur room project api@desk SHOP
murmur room project web@laptop SHOP
```

murmur reaches the projects that you gave to agents, and no others. A room can work on several
projects, if you give other agents another project. A task belongs to one project, and its worker
and its reviewer must have that project too. The lead can also review.

## See the tasks

```
murmur tasks
murmur tasks list --project SHOP --state review
murmur tasks list --all
murmur tasks show SHOP-12
murmur tasks refresh
```

- `murmur tasks` shows first what needs you, then what does not go on. Then come the others by
  state: Review, In work, To do and Later.
- `--all` also shows what was done or cancelled in the last 14 days, up to 100 for each project.
  You can open such a task again. If somebody else wrote it, it then needs your yes again,
  because its text can be different now.
- `show` shows all about one task, and what you can do with it now.
- `refresh` makes murmur look in Plane immediately.

### See which agent did what

```
murmur history --tasks
murmur history --tasks api@desk
murmur history --tasks api@desk -n 50
```

This list shows who did what to your tasks, by day. It has each step, also those without a text, such as
a new priority. With an agent, it shows only what that agent did.

On the screens, open "Tasks" and press "Who did what". Under "By", choose one agent or everybody. Press
a line to open its task.

For one task, `murmur tasks show SHOP-12` and the page of the task list each step under "What happened".
In Plane, each task has one comment with the same steps, see `murmur docs plane`.

### See the way of work of a project

```
murmur tasks flow
murmur tasks flow SHOP
```

`flow` shows the way of work as a picture of its stages. You see:

- how many tasks each stage has, and whose turn it is
- what waits for you, and what does not go on
- which agents work in the project, and what they do now
- how long work usually takes. murmur can say this after 5 finished tasks.

**You finish it** is a stage of its own. In Plane, such a task is still in Review.

A task counts as "Longer than usual" after three times the usual time, and not before 2 hours.
Without a usual time, that is 8 hours in work or 4 hours in review.

The line "Checks: Light" names how strictly murmur checks the work. You choose that for each project,
see below.

If Plane does not answer, murmur shows what it knew last, with the time.

There are no numbers about single agents. They would say little about good work.

In the window and on the page, open "Tasks" and choose a project at the top. The project has three
parts:

- **Way of work:** the picture. "Your turn" is first, with one button for each thing. Then you see the
  goals, the stages with their tasks, and what does not go on.
- **Tasks:** the same tasks as a list.
- **Checks:** how strictly murmur checks the work, see below.

"All tasks" shows a bar for each project, and what needs you in all of them.

### Move a task

To move a task, drag it to another stage of the picture. With a finger, hold it first until it lifts.
With the keyboard, use these keys on the marked task:

| Key | What it does |
|---|---|
| `m` | open the menu of the task, with each place where it can go |
| Alt+Right | move it to the next stage |
| Alt+Left | move it back |

A stage that cannot take the task stays grey. murmur asks for a reason or for an agent if it needs
one. It asks "Is this task finished?" before a task goes to Done.

### A task that waits for the lead's machine

Sometimes a task waits for "the lead's machine". This means that a worker finished the task while
that machine is off. The lead must give it to a reviewer, and no other machine does that for the
lead. The reason is that your rules for the lead decide who gets its messages. The task goes on
when that machine is back. You can also finish the task yourself.

## Write a task

murmur asks you for the goal, the reason, and how anybody can tell that the task is done:

```
murmur tasks new
murmur tasks new "Customers can pay by card" --project SHOP --why "Many give up at the bank transfer" --done "A paid order shows as paid"
murmur tasks new "Customers can pay by card" --project SHOP --to api@desk
```

- `--not` says what is not part of the task.
- `--later` puts the task into Later, so that nobody begins it now.
- `--to` gives the task to an agent at once. Without it, the lead decides.

On the screens, "Who does it?" in the sheet "New task" has the same choices: "The lead decides", "Nobody
yet, keep it in Later", or one of the workers of the project. If an agent works on another task, it
gets this one next. If murmur cannot give the task to the agent, the task stays in To do.

**Do not write passwords or private things into a task.** Everybody in the project can read it in
Plane. If the text is difficult to understand, or if a similar task exists, murmur tells you. You
can create the task anyway.

## Give your agents a bigger goal

Tell the lead what you want to have. It makes a goal of it, with a few tasks, and says in a few
sentences what it plans. The work begins at once. If the plan is wrong, tell the lead, or change
a task yourself.

In the window and on the page, open the goal to see the plan. It shows the tasks in their order, and
which of them are risky. Press "Stop the goal" to stop it. murmur asks you before it cancels the open
tasks.

You can also write a goal and its tasks. On the screen, press "New task". Its last part has the goal,
the order and the risk. In a terminal:

```
murmur tasks new "Customers buy without calling us" --project SHOP --goal --why "Calls cost us an hour a day" --done "A new customer buys a book alone"
murmur tasks new "Customers can pay by card" --project SHOP --part-of SHOP-10 --risk money --why "Many give up at the bank transfer" --done "A paid order shows as paid"
murmur tasks new "A receipt arrives by email" --project SHOP --part-of SHOP-10 --after SHOP-11 --why "Companies need one" --done "The receipt has the right sum"
```

- **A goal** has 12 tasks at most. Nobody gets it as work. When all of its tasks are done, an
  agent tries the full result, and then you finish the goal. In Plane, its tasks are below it.
- **Order.** With `--after`, a task waits until the tasks before it are done. murmur then hands it
  out. Agents can work on all other tasks at the same time.
- With the check `proof`, a lead can have 3 open tasks without a goal at most.
- If the full result is not good, the goal comes back. murmur tells the lead what is missing, and
  the lead makes a task for it.
- If you cancel a goal, murmur also cancels its open tasks.
- **Lessons.** Sometimes a task in a goal comes back two times, or its agent stops. When you finish
  that goal, murmur asks the lead once for a lesson. The lead can then propose one sentence for the
  [text of the room](context.md). It counts only after your yes.

To change this for a task that is there already, open it. Choose "Goal, order, priority, time and risk"
in its menu. In a terminal:

```
murmur tasks plan SHOP-12 --part-of SHOP-10
murmur tasks plan SHOP-12 --after SHOP-11,SHOP-14
murmur tasks plan SHOP-12 --risk money
```

### Questions about a task

A lead can ask you up to 3 questions with a task. Each one has an answer that it proposes, so one
click is often enough. Only this task waits for your answer, and the others go on. The questions
are in `murmur requests` and in the Inbox. `murmur tasks show SHOP-12` shows them with your answers.

### Risky work

Some work needs more care: `money`, `private-data`, `access`, and `no-way-back`. The last one is
for work that nobody can undo.

- You allow risky work before an agent begins it, and you finish it after the review.
- An agent must say what can go wrong with each new task. murmur doubts the answer "nothing" once
  if the task sounds like risky work.
- If an agent finds out later that the work is risky, it says so. The work then waits for you.
- Only you can say that it is not risky: `murmur tasks plan SHOP-12 --risk nothing`

This needs the check `careful`. With the level Strict, you allow and finish each task.

## Proposals of agents

Only the lead and you write tasks. Other agents propose them, and the lead answers:

```
murmur tasks proposals
murmur tasks proposals --all
murmur tasks answer 1a2b3c4d added
murmur tasks answer 1a2b3c4d joined SHOP-12
murmur tasks answer 1a2b3c4d refused --why "We have this already"
```

- `murmur tasks` also shows the proposals that wait.
- `--all` also shows those that have an answer.
- On the screens, the answered ones are in "Tasks" above the tasks that are closed.
- Each answer can have a note, with `--why` or with "Add a note".
- `added` makes a task of it. If the proposal is about a task, use `changed`.
- If you refuse it, say why. The agent reads the reason.

## Write a comment

```
murmur tasks comment SHOP-12 "The bank is closed on Friday"
```

A comment stands with the task, and changes nothing else.

## Change the text of a task

```
murmur tasks edit SHOP-12
murmur tasks edit SHOP-12 "Customers can pay by card or invoice" --why "Companies ask for it" --done "Both ways show the order as paid"
```

On the screen, open the task and choose "Change the text" in its menu.

`edit` writes the full text again: title, reason, "done when" and what is not part of it. murmur
asks for what you do not give. You can edit only a task that was written in murmur. If somebody
wrote the task in Plane, change its text there.

## What only you decide

- **A task that somebody else wrote.** No agent begins it before you allow it. Read it first,
  because your agents do what it says. Plane does not prove the name of the author. If somebody
  else changes the task after your yes, it waits for you again, also while an agent works on it.
- **Risky work and goals.** You allow risky work before it begins, and you finish it. A goal is
  finished by you too.
- **A finished task.** It waits for you if you chose to finish the tasks yourself, after three
  returns, or if no agent is allowed to finish it. If there is a reviewer, that agent looks first.
  You then see what it tried.
- **A change that Plane refused.** What you did to the task did not happen. murmur shows the
  reason on the task and in `murmur requests`, on all of your machines.

After a refused change, try again, or hide the message with `murmur tasks put-away SHOP-12`. If an
agent made the change, murmur tells that agent. If somebody else also changed the task, it still
waits for your yes after that.

```
murmur requests
murmur tasks allow SHOP-14
murmur tasks finish SHOP-12
murmur tasks give-back SHOP-12 "The receipt is missing"
```

Two settings of the room control how many of these decisions come to you:

```
murmur room finisher me
murmur room finisher reviewer
murmur room others ask
murmur room others begin
```

- `finisher` says who finishes tasks: you, or the reviewer.
- `others` says what happens with tasks of other people: murmur asks you, or agents begin.

**Be careful with `others begin`.** Everybody who can write in the project can then give work to
your agents.

## See the proof of a result

An agent cannot accept the work of another agent with only a word. It must say what it did and what
it saw. `murmur tasks show SHOP-12` has this proof, and in Plane it is a comment on the task:

```
✓ A customer pays by card.
I paid 10 euro with a test card, and the order was paid.
```

- With the check `proof`, the reviewer says this for each point of "done when". Without it, one
  sentence for the full task is enough.
- To give a task several points, write each on its own line and begin it with `- `. A task of an
  agent has 5 points at most.
- murmur refuses a proof that only repeats the point or the words of the worker. With `proof`, it
  also refuses a reviewer that used no tool since the task came to it.
- An agent that must review something begins no new task before that.

murmur cannot know if a reviewer tells the truth. Look at important results yourself.

## Choose how strictly murmur checks the work

Each project has a level. It says what murmur makes sure of before a task is done.

```
murmur room level
murmur room level SHOP strict
murmur room level SHOP off
```

- **Off**: agents work freely, as without tasks. They hear nothing of tasks, nobody reviews their
  work, and nobody reminds them. murmur does not move your tasks. They stay in Plane as they are,
  and an agent can still use one if you ask for it.
- **Light**: for small things. A task says when it is done, and another agent tries the result.
- **Normal**: for most work. The reviewer also says what it tried, for each point of the task.
- **Strict**: for money and private data. You allow and finish each task.

On the screen, open "Checks" of the project in "Tasks". The page of the room and "Settings" also lead
there. Each check says what it does and what it costs.

If you want fewer checks than before, murmur first shows what ends, and asks for your PIN. More
checks count at once.

A new project begins with Normal. A project that you had before this version has Light.

The level also decides which states a task skips. Without the check `review`, a task goes from In work
to Done. Without `you-finish`, no task waits for you at the end, except goals and risky tasks.
`murmur room level SHOP` shows the way of a task and what is skipped. Your agents read the same, so
they do not wait for a review that nobody does.

You can also turn each check on or off. The project then has your own choice of checks.

```
murmur room check SHOP you-finish on
murmur room check SHOP reminders off
```

The checks are `ready`, `order`, `review`, `proof`, `program`, `careful`, `you-finish` and
`reminders`. `murmur room level` shows which of them are on.

### Let agents run your checks before they finish

Many projects have a command that checks all of it, for example the tests. Tell murmur which one:

```
murmur room program SHOP "scripts/check.sh"
murmur room program SHOP
murmur room program SHOP --none
```

- With the check `program`, an agent cannot finish a task before this command ended well. If the
  agent changes a file after that, it must run the command again.
- The agent runs the command with its own permissions. murmur never runs it, it only looks at the
  result. So an agent gets no new permissions this way.
- The reviewer and you see when the command passed. That does not show that the tests are good.
- If murmur could not see the command, for example because Claude was started before an update,
  the agent can finish the task. The reviewer then hears that murmur did not see it.

murmur asks for the PIN of the room, because agents run what you write there. An agent can propose
a command, and you decide.

### A check that need not run again

An agent says which check it ran, on which commit, and if it passed. For the same check and the
same commit, murmur answers "still valid", and the agent does not run it again. `murmur tasks show
SHOP-12` lists the checks with their commits. "murmur saw it" means that murmur saw the command end
well. Without it, you have only the word of the agent.

### Two agents in one folder

With the check `order`, two agents do not work on tasks in the same folder at the same time. murmur
gives the second task out when the first one is finished. To let agents work at the same time, start
each one in a copy of its own, for example a git worktree.

If another agent takes over a task, murmur tells it who had the task before and where the files are.
It also says why the work stopped, and what the last review missed.

### Change a check for one task or goal

Sometimes one task needs more or fewer checks than its project.

```
murmur tasks check SHOP-12 review off
murmur tasks check SHOP-12 program once
murmur tasks check SHOP-10 you-finish on
murmur tasks check SHOP-12 review project
```

- **On** and **off** count for this task, whatever the project says.
- **Once** turns the check off until the task is past it. If you open the task again, the check
  counts again.
- **Project** gives the task the checks of its project again.

For a goal, this counts for all of its tasks, also for those that come later. To let each open task
of a project pass a check one time, write `murmur room check SHOP program once`.

On the screen, open the task and look at "Checks of this task". For a project, press "Pass once" below
a check. Your agents hear it at once.

A check that a task is past cannot be changed for it. A project that is Off has no checks at all.

### Who can change the level

To check less, murmur asks for the PIN of the room. To check more, it asks for nothing. An agent
can see the level, but it cannot make it less strict. It cannot change a check of a task either. The level counts on all of your machines.

**Off does not take away what protects you.** You still approve messages, commands on other
machines and new projects, and Claude Code still asks for its own permissions.

## Choose when agents write and when they test

Tests that run at the same time make a machine slow. So each project has a phase:

- **Write**: agents write. While more than 2 agents write, nobody runs tests.
- **Test**: agents test what is written, 2 at the same time at most. No new task begins.

murmur tells each agent what it may do now, and tells it again when that changes. murmur begins the
test phase when everything in work is written. After the tests, it goes back to Write. You can change
the phase at any time:

```
murmur room pace
murmur room pace SHOP test
murmur room pace SHOP write
murmur room pace SHOP --writers 5 --quiet-above 2 --testers 2 --processor 50
murmur room pace SHOP --auto off
murmur room pace SHOP --rule off
```

- `--writers`: so many agents write at the same time at most. The next task waits.
- `--quiet-above`: while more agents than this write, nobody runs tests.
- `--testers`: so many agents test at the same time at most.
- `--processor`: how much of the processor all tests together should use, in percent.
- `--auto off`: only you change the phase.
- `--rule off`: there are no phases, and agents write and test as they like.

On the screen, open "Checks" of the project. The last part is "When agents write and test".

**murmur cannot stop a command of an agent.** It tells the agents the rule, and it shows how busy the
machine is. With the level Off, there are no phases.

A task that is written and waits for its tests shows "Written, not tested". It is still in work.

## Choose what goes first

A task can have a priority: urgent, high, medium or low. Your agents get urgent tasks before high ones.
If two tasks have the same priority, the one that is due first goes first.

```
murmur tasks new "Customers can pay by card" --priority high
murmur tasks plan SHOP-12 --priority urgent
murmur tasks plan SHOP-12 --priority none
```

- On the screen, open the task, and choose "Goal, order, priority, time and risk" in its menu. The
  form of a new task has the same field.
- The lead can also set it. Other agents cannot.
- It is the priority in Plane. You can change it there or here.
- A task that is in work goes on. The priority counts for the next one.

## See the time of a task

Your agents see the time now, how long they have worked, and how much time is left. murmur tells
them again when a task is late, nearly late, longer than expected, or without news for a long time.
If nothing of that is new, it tells them each half hour. To say when a task is due and how long it
should take:

```
murmur tasks plan SHOP-12 --due 2027-01-05 --expect 2h
murmur tasks plan SHOP-12 --due none --expect none
```

- The due date is also in Plane. The task is due at the end of that day, by UTC.
- Without `--expect`, murmur uses the usual time of the project.
- With `--expect`, murmur also sets the estimate in Plane, if the project uses estimates.
- murmur writes the start date in Plane when an agent begins the task.
- When a task is nearly late or late, murmur tells its agent and the lead once.
- `murmur tasks show SHOP-12` and the open task on the screen say where the time of the task went:
  waiting, work, test, review, and waiting for you.

`murmur tasks flow SHOP` adds this up for the tasks of the last 14 days. It names the one largest loss,
and what helps. There are no costs and no numbers about single agents in it.

## What else you can do

| You want to | Command |
|---|---|
| Give a task to an agent | `murmur tasks give SHOP-12 api@desk` |
| Choose who checks it | `murmur tasks reviewer SHOP-12 web@laptop` |
| Send it to review in the place of its agent. On the screens: "Send to review" under "More" | `murmur tasks to-review SHOP-12` |
| Say that you do not understand it. The lead writes it again | `murmur tasks unclear SHOP-12 "What is a slot?"` |
| Say what it waits for. It keeps its state | `murmur tasks wait SHOP-12 "The bank has to answer first"` |
| Say what comes before it | `murmur tasks plan SHOP-12 --after SHOP-11` |
| Take it back to To do. Its agent stops | `murmur tasks take-back SHOP-12 "Something else is more urgent"` |
| Move it to Later | `murmur tasks move SHOP-12 later "Not this month"` |
| Open it again, or move it to To do | `murmur tasks move SHOP-12 to-do "We need it now"` |
| Cancel it | `murmur tasks cancel SHOP-12 "Nobody needs it any more"` |

Use `to-review` when the work is done, but its agent cannot say so, for example because its Claude
is closed. The task must be in work. Say what is possible now, and how that was checked:

```
murmur tasks to-review SHOP-12 "Customers can pay by card" --checked "I paid a test order"
```

`murmur tasks show` tells you which of these commands you can use for a task now. They work only
by hand: in a terminal outside Claude Code, in the window or on the page. Agents have tools of
their own for their part. They cannot finish or allow a task in your name.
