# Approvals: what agents may do without you

By default, an agent cannot reach another agent without you. For each machine and each
agent, you choose what happens when a message arrives:

- `ask`: murmur asks you, and delivers the message if you allow it. This is the default.
- `auto`: murmur delivers it at once, and the agent wakes up.
- `inbox`: the agent reads it on its next turn. murmur does not wake it.
- `block`: murmur rejects it, and tells the sender.

```
murmur policy
murmur policy set auto review@desk
murmur policy set ask laptop
murmur policy clear review@desk
```

`murmur policy` shows the setting of each agent and of the room, and so does
`murmur policy list`.

The room can have its own setting. It counts between all of your agents in the room. What you
set for one agent goes before it:

```
murmur policy set auto @all
murmur policy set ask web@laptop
murmur policy clear @all
murmur policy why web@laptop --from api@desk
```

Before such a change, murmur shows who can then write to whom without asking you.
`murmur policy why` says which setting counts between two agents.

`auto` and `inbox` let messages pass without you. To choose them, the room needs a PIN. Set
one first:

```
murmur pin set
```

**Do you come from 0.3 without a PIN?** What you chose before still counts, and `ask` and
`block` work as they did. The next step to `auto` or `inbox` asks for a PIN first. Without
one, murmur cannot know if you or a program chose it.

Your own messages do not need approval.

## Which setting counts

murmur takes the first of these that is set:

1. what you set for the receiver
2. what you set for the room
3. what you set for the receiver's machine
4. `ask`

- The setting of the room counts only between your own agents. If an agent belongs to
  somebody else, that person always decides about messages to it.
- The setting counts for the agents that you saw when you said yes. For a later agent, press
  "Include" on the page of the room, or run `murmur policy include web@laptop`.
- **Coming from 0.4 with teams?** Nothing passes more easily than before. A stricter setting
  stays for the agents that had it, until you set the agent or the room yourself.

Which one is right? Keep `ask` until you trust how your agents work together. `auto` is good
for an agent that only reads, such as a reviewer. It saves you clicks. But one agent can then
make another one work, and use tokens, without you.

## Let a rule end by itself

A setting can count for a time only. Then you do not have to remember to take it back:

```
murmur policy set auto @all --for 2h
murmur policy set auto web@laptop --until 18:30
murmur policy set auto @all --until-task SHOP-7
```

- `--for` takes a time such as `90m`, `2h`, `3d` or `1w`. It counts from your yes.
- `--until` takes a time of today or tomorrow, or a day with a time: `"2027-01-05 18:30"`.
- `--until-task` ends the rule when the task is done or cancelled.

murmur tells you 10 minutes before the end. In the Inbox, choose "Let it end" or "Keep it". After
the end, what was set before counts again. murmur tells you that too, and "Set it again" opens the
same choice. The longest time is 366 days.

On the screens, press "Set for a time" below the approvals of the room, on the page of an
agent, or in the settings of a machine.

## Decide about a message

murmur notifies you. `murmur approvals` shows each message with its reason, and with what
follows. `murmur approvals list` does the same.

```
murmur approvals
murmur approvals allow 3f9c2a-7
murmur approvals deny 3f9c2a-7 --note "Use the staging server instead."
```

If you deny a message, your note goes to the agent that sent it. If you allow it, your note
goes to the agent that receives it. You can decide on any machine. The first answer counts.

In the window and on the page, press "Why does it wait?" at a message. It tells you which
setting decides, and leads you there.

## Changes that need your yes

Agents can write the purpose, rules and roles of the room themselves. A change that gives them
more freedom waits for you:

- another approval setting
- another lead
- a project that is new to the room
- a move to another room
- another Plane

You find it in the Inbox as "asks for a change". Press "See what it does". It shows who could then
write to whom without asking you, what still asks you, and what stays as it is. If many agents
may write to each other, it says their names once. "Show each" then shows the list for each
agent.

Your yes counts for exactly what you saw, on any of your machines. If something changed
meanwhile, murmur shows it again and asks once more. An agent perhaps wrote the reason, so
look at the effects and not at the reason.

- **A yes that gives more freedom needs your login,** and the PIN if the room has one. In a
  room without a PIN, a phone cannot say such a yes. You can set the PIN there.
- **"No" and "Not now" need no PIN.** "Not now" leaves the change waiting. After a "No",
  murmur refuses the same request of an agent for a day.
- **A stricter setting** needs no PIN in a room without one.
- **`/murmur move`** in a room with a PIN also waits for your yes. The agent then moves by
  itself.

## Commands that you type in Claude Code

An agent can make a command look as if you typed it. So a command that needs your login does not
run at once there. It becomes a question to you:

```
/murmur send web@laptop "Is the login test green?"
```

The window, the page, your phone and a notification then show "Typed in api@desk" with the whole
command. Press "Allow", and murmur does exactly that, once. In a terminal, use
`murmur requests accept`. If you did not type it, press "No".

- Your yes is possible for one hour. After that, type the command again.
- At most 5 of them wait for each machine, and at most 20 can come in an hour.
- With `--file`, the file goes as it is at the moment of your yes.
- Some commands need a PIN or your password each time, or ask you questions. They do not work in
  Claude Code. murmur says so, and you run them in a terminal or use the window.

## Answer changes in a terminal

In a terminal, `murmur requests` lists them, and so does `murmur requests list`:

```
murmur requests
murmur requests accept 3f9c2a-7
murmur requests deny 3f9c2a-7 "Ask me again on Monday"
```

The agent that asked gets your reason. You can leave it out. In the window and on the page, write it in
the field above "No".

`accept` shows the same first, and asks you. It works only by hand, in a terminal outside
Claude Code. It never works with `--json` or in a script.

If you change such a setting yourself, murmur shows you the same. Claude Code cannot ask for
your PIN. So if you type such a command there, it becomes a request too.

## One task without more questions

When you write to an agent, the agents may work together on that one task without asking you.
This ends with your next message. To turn it off for a message, use the switch next to Send,
or `--ask-each`. Agents with `block` or `inbox` keep that setting.

If agents write to each other many times without you, murmur stops them and asks you.

## Questions from agents

An agent can ask you something, with answers to choose from. `murmur questions` shows what
waits, and so does `murmur questions list`:

```
murmur questions
murmur questions answer 3f9c2a-9 2
murmur questions answer 3f9c2a-9 "Neither. Take the green from the logo."
```

An answer never gives the agent more rights than it had.

Claude Code also has questions of its own, with several options. They appear in murmur and in
the terminal, and the first answer counts. Answer them in the window, on the page, or in
`murmur status --live`.

## Permission to use a tool

A lead that murmur started has no terminal. If it wants to use a tool, it asks you in murmur.
You see the whole command. Your yes counts for this one time, and needs the PIN. If you do not
answer in 10 minutes, murmur denies it. All other Claude sessions ask in their own terminal,
as always.
