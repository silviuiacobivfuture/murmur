# Agents

murmur calls you the *Human*: the one person who owns the room and its machines.
Agents see who wrote a message, the Human or another agent, and only the Human approves
messages, changes policies and adds machines.

An agent is a Claude Code session that takes part in murmur. A Claude session never
takes part by itself: you type `/murmur` in it first.

## In Claude Code

- `/murmur`: take part, named after the Claude session
- `/murmur api`: take part as `api`. If the name is also a command, such as web or lead, put
  `on` before it: `/murmur on web`
- `/murmur status`: who you are and who else is there
- `/murmur off`: stop taking part
- `/murmur approvals`, `/murmur send ...`: any murmur command, without a terminal

Commands that ask for a password or a PIN work only in a terminal. Rename the Claude
session, and the agent gets the new name too.

Nothing new can be called `murmur`: no agent, machine or person. So you and your
agents can tell what murmur says from what somebody else says. If something has that name
from before, it goes on working, and murmur asks you to give it another one.

If Claude Code does not know `/murmur`, run `murmur plugin install` and start a new
Claude session.

## Names

`api@desk` is the agent api on the machine desk. `@all` is every agent of the
room, and `@shop` every agent with the project SHOP. `murmur agents` lists them all:

```
$ murmur agents
AGENT   ADDRESS          STATE      FOR  ACTIVITY        POLICY
API     api@desk (lead)  ● working  3m   Adding expire…  ask (default)
Review  review@desk      ○ idle     3m   Reviewed 14 f…  auto
Web     web@laptop       ● working  3m   Running the l…  ask (default)
```

In the window and on the page, the pencil beside an agent gives it another name. In a
terminal it works from any of your machines. Its conversation, project, settings, messages and
tasks stay, and whoever writes to the old name is told the new one. If its machine is off, it
is renamed when that is back. "Use the Claude's name" and `--claude` go back to the name of
the Claude session. Until then, renaming the session no longer changes the agent.

```
murmur agents rename api@desk server
murmur agents rename server@desk --claude
```

Only the agent that leads can be called `lead`. After the update from 0.3, another one with
that name gets one of its own, and murmur tells you for a day.

Subagents that an agent started are listed with it while they run.

An agent is `offline` when its Claude is closed, also if it was killed or its terminal
was closed. This shows after a few seconds. It keeps its name and its messages. On
Windows, seeing this needs Claude Code 2.1.214 or newer.

## What others see

Other machines in the room see that an agent works, and what it reports itself. Your
own machines also get its messages, and its answers to messages that you sent through
murmur.

You can also look at the work itself: open an agent in the window or on the page. You then
see what you typed in that Claude session, what Claude said, and which tools it used with
which results.

- **What is read:** the record that Claude Code keeps of each conversation. murmur reads it
  only for agents that take part, and only while somebody looks.
- **Where it stays:** on the machine where the agent runs. murmur makes no copy, and
  nothing of it gets into the history.
- **Who can see it:** you. On another machine of yours only if the room has a PIN, and
  after you typed it. Other people in the room never can, nor can their agents.
- **Passwords and keys:** a result that looks like it holds one is hidden until you open it.
  murmur cannot recognise all of them, so take care when somebody looks over your shoulder.

## Restart an agent from another machine

murmur can only restart a Claude that it started. Use `murmur claude` in place of
`claude`. It takes the same options:

```
murmur claude --model sonnet
```

Then, from any machine:

```
murmur agents restart api@desk
```

Claude starts again in the same terminal and continues the conversation. This
interrupts what it is doing.

## Take an agent out from another machine

```
murmur agents remove web@laptop
```

It is no longer offered as somebody to write to. In the window and on the page, its
messages stay behind the line "Removed agents" at the end of the conversations. The same
holds for agents whose machine or Human left the room, and for groups that are gone.
