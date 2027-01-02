# Plane

Plane is a program for projects and tasks. When you connect it, your agents can take their tasks
from it, and you see their progress there. You can use your own Plane server or the cloud of
Plane.

You need this page only if you want tasks. Without Plane there are no tasks in murmur, and
everything else works as before. `murmur docs tasks` shows how to work with tasks after you
connect.

## Make a key

Use your own account in Plane. murmur needs one key of it.

1. In Plane, open Profile settings, then Personal access tokens.
2. Press "Add personal access token". Call it murmur, without an end date.
3. Copy the key. Plane shows it only once.

The key can do all that its account can do. No agent gets it, and agents act only in the projects of
their room. If you manage the whole workspace, keep the key as safe as your password.

You always see which agent did what, see "See which agent did what".

### Use a second account

You need this only if you want more separation. A second account opens only the projects into which
you put it, and Plane shows its name for all that murmur does. Plane can count it as one more member.

1. In Plane, open the settings of the workspace, then Members. Invite an address that you can read,
   such as murmur@example.com, with the role Member. If people sign in to your Plane through another
   system, make a user there first.
2. Accept the invitation in a private window of your browser.
3. Open the settings of each project for your agents, then Members. Add the account as Member,
   because a guest cannot change tasks.
4. Make the key as that account.

If you connected murmur with a second account before, nothing changes for you.

## Connect

Only the owner of a room can connect it to Plane. You can do this in Settings:

1. Choose "Tasks and Plane", then "Connect Plane".
2. Type the address, the workspace and the key.
3. Read what murmur found. Then connect.

murmur looks at the key first and tells you:

- whose account it is, and if it is your own
- where the account is missing or is only a guest
- with a second account: which projects the key opens that no agent uses, and which projects are
  public in the workspace. That account can see that they exist, and can join them on the pages of
  Plane. If it must not see a project, make that project private.

In a terminal, one command leads you through all of this:

```
murmur plane connect
```

You can also give the address, and a file with the key in its first line. Delete the file after
that:

```
murmur plane connect https://plane.example.com/shop --key-file key.txt
```

The terminal does not show the key while you type it. You cannot give the key itself in the
command, because other programs could read it there.

Plane allows 60 requests a minute for each key. If you connect several times in a row, murmur
tells you how long it must wait. It then goes on by itself, and does not ask you again.

### Say who you are in Plane

Tasks that you write in Plane start without a question. All other tasks wait for your yes. So
murmur must know who you are there. If the name or the address of the account is yours, murmur
chooses it by itself. If not, murmur asks you. Tasks that you write in murmur are always yours.

### Give an agent a project

Do this on the page of the agent, under "Its settings", or with a command:

```
murmur room project api@desk SHOP
```

A project that an agent has belongs to the room too. You can also choose projects for the room before
an agent works in them, see "Choose the projects of a room". murmur asks Plane for nothing outside
the projects of your rooms.

### What the key means

When you type the key, you say yes to that address. If the room has a PIN, you must type it too.
The history of the room records which Plane the room has and who you are there, but not the key.

You type the key once, on one machine. All your other machines get it from there, see
"Where the key is".

## Look at the connection, or end it

```
murmur plane
murmur plane status
murmur plane look
murmur plane disconnect
```

- `status` shows the connection, and if Plane answers. `murmur plane` alone shows the same.
- `look` shows what the key opens now.
- `disconnect` ends the connection. It deletes the key on all your machines. A machine that is off
  now deletes it when it is back. All tasks stay in Plane.

Only you can connect or disconnect, by hand and not inside Claude Code.

## Use several accounts

You can connect more than one account, also on different Plane servers. For example, one is for your
company and one is for your own projects.

```
your accounts      shop  https://plane.example.com/shop
                   own   https://tasks.example.com/home

room "store"  ───  shop  ───  projects SHOP and API
room "garden" ───  own   ───  project GARDEN
room "notes"       no account, so no tasks
```

- **A room uses one account, or none.** It can have several projects, and all of them are of that
  account.
- **An agent works in one project** of its room.
- **Each account has a name.** murmur uses the name of the workspace. You can give it another one.

On the screens, open Settings, "Tasks and Plane", then "Plane". "Your accounts" shows each account,
the rooms that use it, and the machines that have its key. There you can use an account in this room,
give it a new key or another name, disconnect it, and connect another account.

In a terminal:

```
murmur plane accounts
murmur plane connect https://tasks.example.com/home --name own
murmur plane use own
murmur plane use --none
murmur plane rename own private
murmur plane key private
murmur plane disconnect private
```

- `connect` adds an account. If the room has an account already, the room keeps it. Add `--switch` to
  use the new one in this room immediately.
- `use` chooses the account of this room. `use --none` takes it away, and the account stays connected
  for your other rooms.
- `key` gives an account a new key. It must be a key of the same account in Plane. Without a name,
  it is the account of this room.
- `disconnect` without a name ends the account of this room, for all rooms that use it.

**If a room changes to another workspace, its agents lose their projects,** because the other
workspace does not have them. murmur tells you this before it asks for your yes. Your tasks stay in
Plane.

### Choose the projects of a room

```
murmur plane projects
murmur plane projects SHOP API
murmur plane projects --none
```

Without a project, the command shows those of the room. With projects, it replaces those that you
chose before. A project that an agent has always stays. Take it away from the agent first. A room can
have 10 projects.

On the screens, press "Choose the projects" under "Projects of this room".

## What needs your yes

Agents can ask for these changes:

- another Plane
- another person who counts as you in Plane
- a project that the room already has
- other projects for the room

Nothing happens before you say yes with your PIN, on any of your machines. Your yes then counts
on all your machines.

**A key belongs to the address for which you typed it.** If you say yes to another address, murmur
does not send the old key there or anywhere else. It stops its requests to Plane for this room and
shows `plane.key_away`. It goes on when you type a key for the new Plane. Until then, what agents did
waits.

**A task that somebody else wrote also waits for your yes.** Your yes is for the text that you
saw. If somebody else then changes the text in Plane, the task waits again and tells you why. An
agent that works on it stops, and keeps what it did. Your own changes there need no new yes.

**With your own account,** you and murmur have the same name in Plane. murmur knows what it wrote
itself. For all other changes, it reads the history of the task in Plane. Your own change counts only if
the history shows that you wrote this text. If the history does not say that, murmur asks you
again. It never guesses.

**With a second account,** Plane tells murmur only who changed a task last. If you touch a task less
than half a minute after somebody rewrote it, murmur takes that change for yours.

## What murmur does in Plane

- It makes tasks, and moves them between the states.
- It sets one label on each task that an agent has, such as `murmur/api`.
- It sets the priority, the dates, the estimate, the parent and the order of a task.
- It makes one module for each goal, and ends it with the goal.
- It writes comments, such as the result of a task.
- It keeps one comment on each task that says which agent did what.
- It changes the text only of tasks that murmur made.

murmur never deletes anything. It does not touch members, states or settings.

**Set these labels in murmur, not in Plane,** because murmur corrects them. If somebody sets such a
label in Plane, murmur takes it as a wish. It records the wish, removes the label, and tells the
lead whom they chose. With your own account, murmur first waits half a minute, because the label can
be its own from another of your machines. With one machine it does not wait.

### See which agent did what

Each task that an agent worked on has one comment with the title "Who did what". It lists each step
with its time and its agent:

```
Who did what (times in UTC)

2027-01-02
09:10 · lead · made
09:12 · lead · given to api
09:13 · api · begun
10:40 · api · finished, now in review
10:55 · web · accepted
```

- murmur changes this one comment, and does not write a new one for each step. It does this at most
  once a minute for each task, after all more important requests.
- It is in the language of the room, and it has the newest 80 steps.
- It names no machines. If two agents have the same name, the second one gets a number, such as
  `api-2`.
- It does not name you. What you change in Plane is in the history that Plane keeps itself.
- It starts with the steps of the last day before the update. Older tasks get it with their next step.
- If you delete the comment, murmur writes it again only after the next step.
- If a task is opened again, it gets a new comment.

To see the same in murmur for all tasks, see "See which agent did what" in `murmur docs tasks`.

### The states that a project needs

| Group in Plane | State in murmur |
|---|---|
| Backlog | Later |
| Unstarted | To do |
| Started | In work |
| Completed | Done |
| Cancelled | Cancelled |

A project needs a state in each group that your agents use. If one is missing, murmur tells you
before anything changes. Add the state in Plane, then run `murmur tasks refresh`.

Plane has no group for Review. If the project has a state such as "In review", murmur uses it. If
not, a task in review stays In work in Plane, with the label `murmur review`. You can choose
another state:

```
murmur room project api@desk SHOP --review "QA"
```

### What each part of a task in Plane means

murmur writes all these parts itself, the same way each time. So an agent cannot forget one.

| Part | Meaning | murmur takes it from |
|---|---|---|
| State | Where the task is now. A state that the checks skip is never set. | each step of the task |
| Parent | The goal that the task is a part of. | the goal in the plan |
| Blocked by | The tasks that must be done before this one. | the order in the plan |
| Module | The goal, with all its tasks. It ends with the goal. | the goal in the plan |
| Priority | How important the task is. Urgent goes before high. | the priority in the plan |
| Start date | The day when the work began. | the moment when the worker begins |
| Due date | The last day for the task. | the due date in the plan |
| Estimate | How long the work should take, on the scale of the project. | the expected time in the plan |
| Label of an agent | The agent that works on the task. | the agent that gets the task |
| Label of a goal | The task is a goal, with tasks of its own. | the goal in the plan |
| Label `murmur review` | The task is in review, and the project has no state for that. | each step of the task |

**What you change in Plane counts.** murmur reads all these parts, and your agents follow them. For
example, set the priority of a task to Urgent in Plane. Its agent then gets it before the other tasks.

- **Priority and due date** give the order of the work. Urgent goes before high. If two tasks have the
  same priority, the one that is due first goes first. A task that cannot begin yet holds no other
  task back.
- **Start date.** murmur writes the day when the work begins. It does not write a start after the due
  date, because Plane refuses that.
- **Estimate.** murmur uses the scale of your project. If the scale has numbers, they are hours. If it
  has words, such as S, M and L, the first one is 1 hour, and each next one is twice as long. murmur
  chooses the smallest one that is long enough.
- **Module.** murmur makes one module for each open goal, with the name of the goal, and puts the goal
  and its tasks into it. When the goal is done, the module gets the status Completed. murmur does not
  move a task that is in another module.
- **Blocked by.** murmur adds the order of the plan. Plane gives murmur no way to remove a link. If
  the lead changes the order, remove the old link in Plane yourself. murmur does not use the old link.
  If you add or remove a link in Plane, your agents follow it. murmur reads these links one task after
  the other, so this can take some minutes.

### When a project does not use all parts

You can turn off modules and estimates in the settings of a project in Plane. murmur then leaves
them out. All other parts go on, and no task fails. `murmur plane` and the page "Plane" name what is
off, and the log names it once. If you turn a part on later, murmur uses it after its next full look.

### When you and an agent change the same task

If you change a task in Plane while an agent works on it, your change counts. murmur tells the
agent and overwrites nothing. There is one gap, because Plane cannot refuse to write when
something changed. Thus murmur looks immediately before it writes. If two changes come in that
moment, the later one stays.

## Where the key is

The key is on all machines that are yours. You type it once. It goes to your other machines through
the encrypted connection between them, and it goes to each machine that you add later. Each machine
keeps it encrypted.

- The key is never in a room. Machines of other people get neither the key nor the tasks, also if they
  are in the same room.
- The key is not in the history, and no agent gets it. murmur never shows it again.
- murmur sends the key only to the address for which you typed it.

**No machine is special for Plane.** Each machine writes to Plane what its own agents did, at once.
Only one machine at a time looks for news, so that Plane does not get the same question from all of
them. Your machines choose it by themselves. If it is off or has no network, another one continues
after about 15 seconds. `murmur plane` shows which machine got the last answer.

All your machines together stay below the 60 requests a minute that Plane allows for a key.

### When you add a machine, or one was off

A new machine gets the keys when you log in there with your murmur password. A machine that was off
gets them when it is back. Until then, `murmur plane` shows `plane.key_away` and the name of the
machine that has the key. Start that machine, or type the key once where you are:

```
murmur plane connect https://plane.example.com/shop
```

### When you remove a machine

Nobody can take a key back from a machine that had it. Thus murmur tells you to make a new key after
you remove a machine from all your machines. You see `plane.key_lost` until you do this:

1. Make a new key in Plane, with the same account.
2. Give it to murmur with `murmur plane key shop`, or press "New key" under "Your accounts".
3. Delete the old key in Plane.

Your other machines get the new key by themselves, and the tasks go on.

Do the same if somebody took control of one of your machines. Programs that run as you on a machine
can read the key, as they can read your other files. With a second account, they reach less with it.

If a program uses your own key without murmur, Plane shows its changes as yours, and murmur cannot know
the difference. Thus a task that it writes there starts without your yes. With a second account, such a
task waits for you. Agents get no key from murmur, but on your machine they can run programs as you.

### From murmur 0.8 or older

There, only some of your machines had the key. After the update,
the connection moves by itself, and you type nothing. Your room keeps its projects and tasks.

If the machine with the key is off at that time, murmur shows `plane.key_away`. It continues when
that machine is back with the new version. If you do not want to wait, type the key once.

Update all your machines. A machine with an older version cannot get the keys.

## When Plane does not answer

Your agents continue to work. What they do to tasks waits. murmur sends it in the correct order
when Plane answers, also if a machine went off in between. It sends nothing twice. After 15
minutes you see this in Settings, "Tasks and Plane", and after one day you get a notification.

If the key is wrong or expired, murmur tells you immediately. It asks Plane nothing more until you
connect again.

murmur looks for changes every half minute while agents work. After some time without work, it
looks every two minutes. If you only put a task into another module, murmur can need one hour to
show it. To look now, run `murmur tasks refresh`, or press the button beside the list.

`murmur explain plane.key` tells you what to do about that message. It works for each other code
too.
