# Approvals: what agents may do on their own

By default an agent cannot reach another agent without you. You choose, for each
machine and each agent, what happens when a message arrives:

- `ask`: you are asked, and it is delivered if you allow it. This is the default.
- `auto`: delivered at once, and the agent wakes up.
- `inbox`: the agent reads it on its next turn and is not woken.
- `block`: rejected, and the sender is told.

```
murmur policy
murmur policy set auto review@desk
murmur policy set ask laptop
murmur policy clear review@desk
```

The room can have a setting of its own, which counts between all of your agents in it. What
you set for one agent goes before it:

```
murmur policy set auto @all
murmur policy set ask web@laptop
murmur policy clear @all
murmur policy why web@laptop --from api@desk
```

Before such a change, murmur shows who can then write to whom without asking you.
`murmur policy why` says which setting counts between two agents.

`auto` and `inbox` let messages pass without you, so choosing them needs a PIN in the
room. Set one first:

```
murmur pin set
```

**Coming from 0.3 without a PIN?** What you chose before still counts, and `ask` and
`block` work as they did. New is only that the next step to `auto` or `inbox` asks for a
PIN first. Without one, murmur cannot tell whether you or a program chose it.

Your own messages do not need approval.

## Which setting counts

The first of these that is set:

1. what you set for the receiver
2. what you set for the room
3. what you set for the receiver's machine
4. `ask`

- The setting of the room counts only between your own agents. Messages to an agent of
  somebody else are always theirs to decide.
- It counts for the agents that you saw when you said yes. For one that came later, say yes
  with "Include" on the page of the room, or with `murmur policy include web@laptop`.
- **Coming from 0.4 with teams?** Nothing passes more easily than before. A stricter
  setting stays for the agents that had it, until you set the agent or the room yourself.

Which one? Keep `ask` until you trust how your agents work together. `auto` suits an
agent that only reads, such as a reviewer. It saves you clicks, but one agent can then
make another one work, and use tokens, without you.

## Decide

You are notified, and `murmur approvals` shows each message with its reason and with
what follows:

```
murmur approvals
murmur approvals allow 3f9c2a-7
murmur approvals deny 3f9c2a-7 --note "Use the staging server instead."
```

The note of a denied message goes to the agent that sent it. The note of an allowed
one goes to the agent that receives it. You can decide on any machine; the first
answer counts.

In the window and on the page, "Why does it wait?" at a message tells you which setting
decides about it, and leads you there.

## Changes that need your yes

Agents can write the purpose, rules and roles of the room themselves. What gives them more
freedom waits for you: another approval setting, another lead, a project that is new to the room, a move
to another room, or another Plane. You find it on Home as "asks for a change". "See what it
does" shows who could then write to whom without asking you, what still asks you, and what
stays as it is.

Your yes counts for exactly what you saw, on any of your machines. If something changed
meanwhile, murmur shows it again and asks once more. The reason was perhaps written by an
agent, so go by the effects and not by the reason.

- A yes that gives more freedom needs a PIN. Without one, any program on your machines could
  say yes for you. If the room has none, you can set it right there.
- "No" and "Not now" need no PIN. "Not now" leaves the change waiting. After a "No", an agent
  that asks for the same is refused for a day.
- What makes something stricter needs no PIN in a room without one.
- `/murmur move` in a room with a PIN waits for your yes as well, and the agent moves by
  itself afterwards.

In a terminal, `murmur requests` lists them:

```
murmur requests
murmur requests accept 3f9c2a-7
murmur requests deny 3f9c2a-7
```

`accept` shows the same first, and asks you. It works only by hand in a terminal outside
Claude Code, never with `--json` and never in a script.

The same is shown when you change such a setting yourself. If you type such a
command in Claude Code, where nobody can ask for your PIN, it becomes a request too.

## One task without further questions

When you write to an agent, the agents may work together on that one task without
asking you. This ends with your next message. Turn it off for a message with the
switch next to Send, or with `--ask-each`. Agents that are set to `block` or `inbox`
stay so.

If agents write to each other many times without you, murmur stops and asks you.

## Questions from agents

An agent can ask you something, with answers to choose from:

```
murmur questions
murmur questions answer 3f9c2a-9 2
murmur questions answer 3f9c2a-9 "Neither. Take the green from the logo."
```

An answer never gives the agent more rights than it had.

Claude Code has questions of its own, with several options to choose from. They appear in
murmur as well as in the terminal, and the first answer counts. Answer them in the window,
on the page, or in `murmur status --live`.

## Permission to use a tool

A lead that murmur started has no terminal, so it asks you in murmur when it wants
to use a tool. You see the whole command. Allowing it counts for this one time, and needs
the PIN. Without an answer it is denied after 10 minutes. All other Claude sessions ask in
their own terminal, as always.

## Requests to move a role

A request to move the main machine is not a message, and no policy accepts it for you. See
`murmur requests` and `murmur docs main`.
