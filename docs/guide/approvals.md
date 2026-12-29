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

A team can have a setting of its own, which counts only between its members. One member can
have another one there:

```
murmur policy set auto @shop
murmur policy set ask web@laptop --in shop
murmur policy clear @shop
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

An agent's own setting comes before the one of its machine. Your own messages do not
need approval.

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

## Changes that need your yes

Agents cannot change what protects you. They ask, and the change waits:

```
murmur requests
murmur requests accept 3f9c2a-7
murmur requests deny 3f9c2a-7
```

`accept` shows once more what would be different, and asks you. It works only by hand in a
terminal outside Claude Code, never with `--json` and never in a script. The window and the
page show the same. If something changed since you looked, murmur shows it again and asks
again. What lets more pass without you needs a PIN in the room.
