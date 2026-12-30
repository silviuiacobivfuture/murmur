# Tasks

You write what you want to have, and your agents share the work. The tasks are kept in
Plane, a program for projects. Without Plane there are none, and everything else in murmur
works as before.

## Turn them on

1. Connect Plane: `murmur docs plane`.
2. Turn tasks on for the room, and say who does them and who checks them.
3. Give each of these agents a project of Plane. murmur then reaches that project, and no
   others.

```
murmur plane connect
murmur room tasks on
murmur room role api@desk worker
murmur room role web@laptop reviewer
murmur room project api@desk SHOP
murmur room project web@laptop SHOP
```

A room can work on several projects: give other agents another one. A task belongs to one
project, and its worker and its reviewer have that project too. The lead can review as well.

## See them

```
murmur tasks
murmur tasks list --project SHOP --state review
murmur tasks list --all
murmur tasks show SHOP-12
murmur tasks refresh
```

What needs you comes first, then what does not go on, then the rest by its state: Review, In
work, To do and Later. `--all` also shows what was done or cancelled within the last 14 days,
up to 100 of each project, so that you can open it again. One that
somebody else wrote then needs your yes again, since its text may be another one by now.

A task that waits for "the lead's machine" was finished while that machine is off. The lead
gives it to a reviewer, and no other machine does that in its name: who gets a message from
the lead depends on what you allowed the lead. It goes on by itself once that machine is back,
or you finish it yourself.

## Write one

murmur asks for the goal, the reason, and how anybody can tell that it is done:

```
murmur tasks new
murmur tasks new "Customers can pay by card" --project SHOP --why "Many give up at the bank transfer" --done "A paid order shows as paid"
```

Everybody in the project can read it in Plane. Leave out passwords and private things. If the
text is hard to understand, or there is a similar task, murmur says so, and you can do it
anyway.

## What only you decide

- **A task that somebody else wrote.** No agent begins it before you allow it. Read it first:
  your agents do what it says. The name of its author in Plane is not proven. If somebody
  else changes it after your yes, it waits for you again, also while an agent works on it.
- **A finished task**, if you chose to finish the tasks of the room yourself, or if nobody else
  may do it.
- **A change that Plane refused.** What you did to a task then did not happen. murmur shows
  the reason on the task and in `murmur requests`, on all your machines, until you try it
  again or put it away with `murmur tasks put-away SHOP-12`. An agent hears of its own. If
  somebody else also changed the task, it still waits for your yes after that.

```
murmur requests
murmur tasks allow SHOP-14
murmur tasks finish SHOP-12
murmur tasks give-back SHOP-12 "The receipt is missing"
```

Two settings of the room decide how much of this reaches you:

```
murmur room finisher me
murmur room finisher reviewer
murmur room others ask
murmur room others begin
```

With `others begin`, whoever can write in the project can set your agents to work.

## What else you can do

```
murmur tasks give SHOP-12 api@desk
murmur tasks reviewer SHOP-12 web@laptop
murmur tasks unclear SHOP-12 "What is a slot?"
murmur tasks wait SHOP-12 "The bank has to answer first"
murmur tasks take-back SHOP-12 "Something else is more urgent"
murmur tasks move SHOP-12 later "Not this month"
murmur tasks cancel SHOP-12 "Nobody needs it any more"
```

`murmur tasks show` says which of these fit a task now. All of them work only by hand in a
terminal outside Claude Code, in the window or on the page. Agents have tools of their own
for their part, and cannot finish or allow anything in your name.
