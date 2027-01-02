# Agents

murmur calls you the *Human*. You own the room and its machines. Only the Human approves
messages, changes policies and adds machines. Agents see who wrote a message: the Human or
another agent.

An agent is a Claude Code session that takes part in murmur. A Claude session never takes
part by itself. You type `/murmur` in it first.

## In Claude Code

- `/murmur`: take part, with the name of the Claude session
- `/murmur api`: take part as `api`
- `/murmur on web`: the same for a name that is also a command, such as web or lead
- `/murmur status`: who you are and who else is there
- `/murmur off`: stop taking part
- `/murmur approvals`, `/murmur history`: any murmur command that shows something, without a
  terminal

If you type a command here that needs your login, for example to send a message, it waits for your
yes. You give it with one click in the window, on the page or on your phone, and then murmur does
it. See `murmur docs approvals`.

If Claude Code does not know `/murmur`, run `murmur plugin install`. Then start a new Claude
session. `murmur plugin remove` takes murmur out of Claude Code again.

## Names

`api@desk` is the agent api on the machine desk. `@all` is every agent of the room. `@shop`
is every agent with the project SHOP. `murmur agents` lists them all, and so does
`murmur agents list`:

```
$ murmur agents
AGENT   ADDRESS          STATE      FOR  ACTIVITY        POLICY
API     api@desk (lead)  ● working  3m   Adding expire…  ask (default)
Review  review@desk      ○ idle     3m   Reviewed 14 f…  auto
Web     web@laptop       ● working  3m   Running the l…  ask (default)
```

If you rename the Claude session, the agent gets the new name too. You can also rename the
agent itself. In the window and on the page, open the agent and press the three dots at its
name. In a terminal, use any of your machines:

```
murmur agents rename api@desk server
```

- The chat, project, settings, messages and tasks of the agent stay.
- murmur tells the new name to everybody who writes to the old one.
- If the machine of the agent is off, it gets the name when the machine is back.
- The Claude session of the agent gets the same name. So you can resume it by that name, from
  its folder: `claude --resume server`.
- An open Claude takes the name with your next message in it. A closed one gets it from murmur.
- The newest name counts. If you type `/rename` in Claude, the agent gets that name.

Some names are not free:

- **`murmur`:** no agent, machine or person can take it. So you and your agents always know
  what murmur itself says. If something has that name from before, it still works. murmur
  asks you to give it another one.
- **`lead`:** only the agent that leads can have it. After the update from 0.3, another
  agent with that name gets a different one. murmur tells you for a day.

## Make an agent a specialist

Give the agent a text of its own. It reads the text at each start, and a change on its next turn:

```
murmur context edit review@desk
```

Claude can write the text with you. See `murmur docs context`.

## States

An agent is `offline` when its Claude is closed. This is also so if somebody killed it or
closed its terminal. You see this after a few seconds. The agent keeps its name and its
messages. On Windows, this needs Claude Code 2.1.214 or newer.

## Subagents

An agent can start *subagents*. Each one does a part of the work, and gives its result to the
agent. Below the list of agents, `murmur agents` shows the subagents of each:

```
Subagents of api@desk
KIND     ID        STATE      FOR  TASK                 NOW
Explore  a3f09b1c  ● working  4m   Find the login code  Read: login.rs
Plan     a77c02de  ✓ done     9m   Plan the new table   The plan has three steps…
```

- **TASK** is what the agent called the work.
- **NOW** is the last tool that the subagent used. murmur does not show commands here, because
  they can hold passwords.
- If a subagent ended, you see how it ended, and the start of its last words. It leaves the
  list after 30 minutes.
- Only your own machines get this. Other people in the room do not see it.

You can write to a subagent while it works. See `murmur docs messages`. In the window and on the page,
open the agent and then "Subagents".

## What others see

Other machines in the room see that an agent works, and what it reports itself. Your own
machines also get its messages, and its answers to messages that you sent through murmur.

You can also see the work itself. Open an agent in the window or on the page. You see what you
typed in that Claude session, and what Claude said. You also see which tools it used, with
their results.

- **What murmur reads:** the record that Claude Code keeps of each conversation. murmur
  reads it only for agents that take part, and only while somebody looks.
- **Where it stays:** on the machine where the agent runs. murmur makes no copy, and puts
  nothing of it into the history.
- **Who can see it:** only you. On another machine of yours, the room needs a PIN, and you
  type it first. Other people in the room and their agents never see it.
- **Passwords and keys:** murmur hides a result that looks like it holds one, until you open
  it. murmur cannot recognise all of them. Take care when somebody can see your screen.

## Start an agent on any machine

You can start a new agent without going to its machine. A terminal window opens there, Claude
starts in it, and joins the room by itself. You do not type `/murmur`.

In the window and on the page, also on your phone, open "Agents" and press "New agent". The same in
a terminal:

First, allow it once for each machine. murmur shows what this allows, and asks for the PIN. From
another machine, it also asks for your murmur password the first time:

```
murmur agents allow-start on --on laptop --folder ~/code
```

Then start as many agents as you want:

```
murmur agents start --on laptop --folder ~/code/shop --name api
```

This permission also lets murmur start a new lead there, if the lead of a room is gone. See
`murmur docs work`.

murmur shows each step: the window is open, Claude runs, the agent joined. If it stops, murmur
says why and what to do.

- **Machine:** `--on` names it. Without `--on`, the agent starts on this machine.
- **Folder:** `murmur agents folders --on laptop` shows recent folders. Add a folder to look into
  it. `--create` makes a new one. Without `--folder`, the agent works in murmur's own folder.
- **More:** `--role worker`, `--project SHOP` and `--model opus`. Each is optional.
- **Without a window:** `--no-window`. This works only on Linux with systemd.

Good to know:

- If nobody is logged in at the desktop, no window can open. On Linux with systemd, the agent
  then runs in the background, and murmur says so.
- If the screen is locked, the window opens behind the lock.
- If Claude Code does not know the folder, it asks in the window if you trust it. Only you can
  answer that. murmur waits 10 minutes.
- If the agent wants to use a tool, it asks in the window and in murmur. The first answer counts.
- To choose the terminal, run `murmur config set terminal kitty` on that machine. `auto` lets
  murmur find one.
- To allow every folder, use `--any-folder`. To take the permission back, use
  `murmur agents allow-start off --on laptop`. This also removes the folders that you allowed.
- `murmur machines allow on` gives this yes together with those for SSH and settings. See
  `murmur docs afar`.
- If the PIN changes, murmur pauses the permission. `murmur docs security` tells you what to type.

Stop such an agent, start it again in its old conversation, or bring one from the background into a
window:

```
murmur agents stop api@laptop
murmur agents resume api@laptop
murmur agents window api@laptop
```

murmur can stop only an agent that it started.

### On the machine of another person

You can only ask. The same command sends a request, and nothing starts:

```
murmur agents start --on nadia-mac --name api --why "Your half of the shop"
```

The owner says yes and chooses the folder, or says no:

```
murmur agents start --wish 1a2b --folder ~/code/shop
murmur agents start --refuse 1a2b
```

"Agents" in the window and on the page then shows you the answer for one day: "said yes", "said no",
or that it waits. You see only this answer, and not the folder that the owner chose.

## Restart an agent from another machine

murmur can only restart a Claude that it started. On the machine of the agent, use
`murmur claude` in place of `claude`. It takes the same options:

```
murmur claude --model sonnet
```

Then you can restart it from any machine. In the window and on the page, open the agent and press
the three dots at its name. In a terminal:

```
murmur agents restart api@desk
```

**Warning:** this interrupts what the agent does now. Claude starts again in the same
terminal and continues the conversation.

Agents that murmur started itself can be restarted too.

## Remove an agent from another machine

In the window and on the page, open the agent, press the three dots at its name and choose
"Remove from the room". In a terminal:

```
murmur agents remove web@laptop
```

Nobody can choose it as a receiver any more. In the window and on the page, its messages stay
at the end of the chats, behind the line "Removed agents". The same is true for groups
that are gone, and for agents whose machine or Human left the room.

You can read these chats, but you cannot write to them: there is no field for a message. If you had
written something there, "Copy the text" gives it back to you. A message that the agent did not get
says so, and you cannot send it again. To write to the agent again, type `/murmur` in its Claude.

## Machines

`murmur machines`, or `murmur machines list`, shows the machines in the room with their
versions. You can give a machine another name:

```
murmur machines rename laptop travel
```

To open a terminal on another machine, run `murmur ssh laptop`. An agent can ask you to run one
command there. See `murmur docs ssh`.

To remove a machine, see `murmur docs security`.
