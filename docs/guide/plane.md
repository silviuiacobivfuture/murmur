# Plane

Plane is a program for projects and tasks. When you connect it, your agents can take their tasks
from it, and you see their progress there. You can use your own Plane server or the cloud of
Plane.

You need this page only if you want tasks. Without Plane there are no tasks in murmur, and
everything else works as before. `murmur docs tasks` shows how to work with tasks after you
connect.

## Make an account for murmur

Give murmur an account of its own in Plane. murmur gets a key, and the key opens all that its
account can open.

- For it: agents reach only the projects into which you put that account. You see in Plane what
  murmur did and what you did. A task from you counts as yours.
- Against it: it takes a few minutes, and Plane can count it as one more member.

If you use your own account, a program that gets the key can do all that you can do. The same is
true for an account that manages the workspace. murmur then warns you, and goes on only if you
say yes.

1. **Make the account.** In Plane, open the settings of the workspace, then Members. Invite an
   address that you can read, such as murmur@example.com, with the role Member. If people sign in
   to your Plane through another system, make a user there first.
2. **Accept the invitation** in a private window of your browser. You then stay signed in as
   yourself in the normal window.
3. **Add the account to projects.** As yourself, open the settings of each project for your
   agents, then Members. Add the account as Member, because a guest cannot change tasks.
4. **Make the key.** As the account of murmur, open Profile settings, then Personal access tokens.
   Copy the key. Plane shows it only once.

## Connect

Only the owner of a room can connect it to Plane. You can do this in Settings:

1. Choose "Tasks and Plane", then "Connect Plane".
2. Type the address, the workspace and the key.
3. Read what murmur found. Then connect.

murmur looks at the key first and tells you:

- whose account it is, and if it seems to be your own
- where the account is missing or is only a guest
- which projects the key opens that no agent uses
- which projects are public in the workspace. The account of murmur can see that they exist, and
  can join them on the pages of Plane. If agents must not see a project, make it private.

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

murmur also asks who you are in Plane. Tasks that you write there then start without a question.
All other tasks wait for your yes. If the key is from your own account, choose that account here.
Tasks that you write in murmur are always yours.

### Give an agent a project

Do this on the page of the agent, under "Its settings", or with a command:

```
murmur room project api@desk SHOP
```

murmur asks Plane for nothing outside the projects of your agents.

### What the key means

When you type the key, you say yes to that address. If the room has a PIN, you must type it too.
Each machine records which Plane the room has and who you are there, but not the key.

## Look at the connection, or end it

```
murmur plane
murmur plane status
murmur plane look
murmur plane disconnect
```

- `status` shows the connection, and if Plane answers. `murmur plane` alone shows the same.
- `look` shows what the key opens now.
- `disconnect` ends the connection.

Only you can connect or disconnect, by hand and not inside Claude Code.

## What needs your yes

Agents can ask for these changes:

- another Plane
- another person who counts as you in Plane
- a project that the room already has

Nothing happens before you say yes with your PIN, on any of your machines. Your yes then counts
for each machine that asks Plane, also after the main machine changed.

**A key belongs to the address for which you typed it.** If you say yes to another address, murmur
does not send the old key there or anywhere else. It stops its requests to Plane and shows
`plane.other`. It goes on when you connect the room again with a key for the new Plane. Until
then, what agents did waits.

**A task that somebody else wrote also waits for your yes.** Your yes is for the text that you
saw. If somebody else then changes the text in Plane, the task waits again and tells you why. An
agent that works on it stops, and keeps what it did. Your own changes there need no new yes.

Plane tells murmur only who changed a task last. If you touch a task less than half a minute after
somebody rewrote it, murmur takes that change for yours.

## What murmur does in Plane

- It makes tasks, and moves them between the states.
- It sets one label on each task that an agent has, such as `murmur/api`.
- It writes comments, such as the result of a task.
- It changes the text only of tasks that murmur made.

It cannot delete anything. It does not touch members, states or settings.

**Set these labels in murmur, not in Plane,** because murmur corrects them. If somebody sets such a
label in Plane, murmur takes it as a wish. It records the wish, removes the label, and tells the
lead whom they chose.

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

murmur uses each part of a task the same way each time. Your agents know these rules.

| Part | Meaning | Who sets it |
|---|---|---|
| State | Where the task is now. A state that the checks skip is never set. | murmur |
| Parent | The goal that the task is a part of. | murmur |
| Label of an agent | The agent that works on the task. | murmur |
| Label of a goal | The task is a goal, with tasks of its own. | murmur |
| Label `murmur review` | The task is in review, and the project has no state for that. | murmur |
| Target date | The last day for the task. | murmur |
| Module | Tasks that belong together for you. | You, in Plane |
| Priority | How important the task is to you. | You, in Plane |
| Start date | The day when you want the work to start. | You, in Plane |

murmur does not change what you set yourself. An agent that misses a module or a priority tells you,
because it cannot set one.

### When you and an agent change the same task

If you change a task in Plane while an agent works on it, your change counts. murmur tells the
agent and overwrites nothing. There is one gap, because Plane cannot refuse to write when
something changed. Thus murmur looks immediately before it writes. If two changes come in that
moment, the later one stays.

## Where the key is

The key is only on the main machine, and on machines that you named to stand in for it. The
machine that is the main one asks Plane. Your other machines get the list of tasks from it. The
key is not in the log, and murmur never shows it again. Machines of other people in the room get
neither the key nor the tasks.

`murmur docs main` shows how to name machines that stand in.

### When another machine gets the key

Each of your machines can write into the log who stands in. A machine that an attacker controls
can do that too. Thus a machine that has the key asks you before another one gets it: "The key of
Plane goes to laptop too".

- Your yes needs your PIN, and counts only on the machine that asks. If the room has no PIN, set
  one first.
- murmur does not ask if you name the new machine on a machine that has the key. Use
  `murmur main order` or the settings there. It also does not ask if you make it the main machine
  there.
- Before your yes, the other machine can stand in and serve the page, but tasks wait.
  `murmur plane` on that machine shows `plane.no_key`.
- If you type the key on a machine that is not the main one, that machine asks you in the same
  way. After your yes it gives the key to the main machine and deletes its own copy.

### Give the key to a machine yourself

Open "Machines", then the machine. In its settings, "Key of Plane" shows if the key is there. "Set" or
"Replace" asks for a key, and gives it to that machine alone. In a terminal, use
`murmur plane connect --on desk`.

### When a machine must not have the key any more

- If you take a machine out of the order, it deletes the key.
- If you remove a machine that had the key, murmur tells you to make a new key.
- If somebody took control of a machine that has the key, they can read it. Remove the machine,
  and make a new key in Plane.

Programs that run as you on such a machine can read the key, as they can read your other files. If
murmur has an account of its own, they reach less with it.

## When Plane does not answer

Your agents continue to work. What they do to tasks waits. murmur sends it in the correct order
when Plane answers, also if another machine became the main one. It sends nothing twice. After 15
minutes you see this in Settings, "Tasks and Plane", and after one day you get a notification.

If the key is wrong or expired, murmur tells you immediately. It asks Plane nothing more until you
connect again.

murmur looks for changes every half minute while agents work. After some time without work, it
looks every two minutes. If you only put a task into another module, murmur can need one hour to
show it. To look now, run `murmur tasks refresh`, or press the button beside the list.

`murmur explain plane.key` tells you what to do about that message. It works for each other code
too.
