# Plane

Your agents can take their tasks from Plane. It works with your own Plane server and with
Plane's cloud. Without Plane there are no tasks in murmur, and everything else works as
before.

## An account for murmur

Give murmur an account of its own in Plane. The key that you type opens all that its
account can open.

- For it: agents reach only what you put that account into. You see in Plane what
  murmur did and what you did. A task from you counts as yours.
- Against it: it takes a few minutes, and Plane may count it as one more member.

With your own account, or one that manages the workspace, a program that gets hold of
the key can do all that you can. murmur warns you then, and goes on only if you say so.

1. **Make the account.** In Plane, open the settings of the workspace, then Members, and
   invite an address that you can read, such as murmur@example.com. The role is Member.
   If people sign in to your Plane through another system, make a user there first.
2. **Accept the invitation** in a private window of your browser, so that you stay
   signed in as yourself.
3. **Add it to projects.** As yourself, open the settings of each project that agents
   should work in, then Members, and add the account as Member. A guest cannot change
   tasks.
4. **Make the key.** As murmur's account, open Profile settings, then Personal access
   tokens. Copy the key: Plane shows it only once.

## Connect

Open the settings of the room, choose Plane, and type the address, the workspace and the
key. Only the owner of a room can do that. murmur looks at the key first and says:

- whose account it is, and whether it seems to be your own
- where the account is missing or only a guest
- which projects it opens that no agent uses
- which projects are public in the workspace. murmur's account can see that they exist,
  and join them in Plane's own pages. Make those private that agents have no business
  in.

In a terminal, one command leads you through all of this:

```
murmur plane connect
murmur plane connect https://plane.example.com/shop --key-file key.txt
murmur plane
murmur plane look
murmur plane disconnect
```

The key is typed without being shown, or read from the first line of a file. It cannot be
given on the command line, since other programs could read it there. Delete the file
afterwards. `murmur plane` shows the connection, and `look` what the key opens now. Only you
can connect or disconnect, by hand and not inside Claude Code.

Plane allows 60 requests a minute for each key. If you connect several times in a row,
murmur says how long it has to wait, goes on by itself, and asks for nothing again.

murmur also asks who you are in Plane. Tasks that you write there then start without asking
you, and all others wait for your yes. If the key is that of your own account, choose that
account here. Tasks that you write in murmur are always yours.

Then give an agent a project, on its page under "About" or with
`murmur room project api@desk SHOP`. murmur asks Plane for nothing outside the projects
that agents have.

Typing the key is your yes to that address, so it needs your PIN if the room has one.
Every machine writes down which Plane the room has and who you are there, but not the
key.

## What needs your yes

Agents can ask for another Plane, for another person who counts as you in Plane, and for
a project that the room already has. Nothing of it happens before you say yes, with your PIN, on
any of your machines. What you allowed then holds for whichever machine asks Plane, also
after the main machine changed.

A key belongs to the address that you typed it for. If you say yes to another address,
murmur sends the old key neither there nor anywhere else: it stops asking, says
`plane.other`, and goes on once you connect the room again with a key for the new
Plane. What agents did meanwhile waits.

A task that somebody else wrote waits for your yes as well, and your yes is for the text
that you saw. If somebody else changes that in Plane afterwards, the task waits again and
says so. An agent that works on it stops, and keeps what it did. What you change there
yourself needs no new yes. Plane tells murmur only who changed a task last: if you touch a
task within the half minute after somebody rewrote it, that passes for yours.

## What murmur does in Plane

- It makes tasks, and moves them between the states.
- It sets one label for each task that has been given to an agent, such as `murmur/api`.
  Set these labels in murmur, not in Plane: murmur puts them right again. A label that
  somebody sets there is a wish: murmur notes it first, then takes the label away, and the
  lead hears whom they chose.
- It writes comments, such as the result of a task.
- It changes the text only of tasks that murmur made.

A project needs a state in each group that your agents use: Unstarted for To do, Started for
In work, Completed for Done, Cancelled for Cancelled, and Backlog for Later. If one is missing,
murmur says so before anything changes. Add it in Plane, then run `murmur tasks refresh`.

Plane has no group for Review. If the project has a state such as "In review", murmur uses
it. If not, a task that is in review stays In work there, with the label `murmur review`.
`murmur room project api@desk SHOP --review "QA"` chooses another state.

It cannot delete anything, and it does not touch members, states or settings.

If you change a task in Plane while an agent works on it, your change counts. The agent
hears of it and nothing is overwritten. The one gap: Plane has no way to write only if
nothing changed, so murmur looks right before it writes. Of two changes within that
moment, the later one stays.

## Where the key is

Only on the main machine and on those that you named to stand in for it. The one that
is the main machine asks Plane, and your other machines get the list of tasks from it.
The key is not in the log, and murmur never shows it again. Machines of other people in
the room get neither the key nor the tasks.

- Any of your machines can write into the log who stands in, also one that somebody took
  over. So a machine that has the key asks you before another one gets it: "The key of
  Plane goes to laptop too". Your yes needs your PIN, and counts only on the machine that
  asks. If the room has no PIN, set one first.
- You are not asked if you name the machine on one that has the key, with
  `murmur main order` or in the settings, or if you make it the main machine there.
- Until your yes the other machine can stand in and serve the page, but tasks wait.
  `murmur plane` there says `plane.no_key`.
- If you type it on another machine than the main one, that machine asks you in the same
  way. After your yes it hands the key over and deletes its own.
- If you take a machine out of the order, it deletes the key.
- If you remove a machine that had it, murmur tells you to make a new key.
- Programs that run as you on such a machine can read it, as they can read your other
  files. An account of its own keeps small what they would reach.
- Somebody who took over a machine that has the key can read it there. Then remove the
  machine and make a new key in Plane.

`murmur docs main` shows how to name machines that stand in.

## When Plane is away

Work goes on. What agents do to tasks waits and is sent in order once Plane answers,
also if another machine becomes the main one meanwhile. Nothing is sent twice. You see
it in the settings of the room after 15 minutes, and get a notification after a day.

If the key is wrong or expired, murmur says so at once and stops asking until you
connect again.

murmur looks for changes every half minute while agents work, and every two minutes when
none did for a while. A task that you only put into another module can take an hour to show it, unless
you look again by hand, with `murmur tasks refresh` or the button beside the list.

`murmur explain plane.key`, or any other code, says what to do about a message.
