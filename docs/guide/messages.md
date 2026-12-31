# Messages and files

## Send

```
murmur send web@laptop "Is the login test green?"
murmur send web@laptop "This is what I see" --file screenshot.png
murmur send @shop "The API is frozen until Monday"
git diff | murmur send review@desk
```

A message you write is delivered without approval, because you wrote it. The agent's
answer comes back to you in `murmur ui` and `murmur history`.

If the agent involves others for your task, they may work together without asking you.
Add `--ask-each` to approve each of those messages.

## Without an address

Write what you want, and murmur finds the room and the agent for it:

```
murmur tell "The search page is slow"
murmur tell "Use this logo on the invoices" --file logo.png
murmur tell "Fix the login" --dry-run
```

In `murmur ui` and on the web page, press `n` for a new message and take "Let murmur
choose".

- It looks at **your agents in all rooms of this machine**, at what each room is for, and
  at your last messages. Agents of other Humans get a message only if you choose them.
- A small Claude on this machine chooses, with your Claude Code login. That takes a few
  seconds and uses a little of your plan. It has no tools and cannot write to anybody: it
  only names the agent, and murmur sends your own words.
- **If it is not sure, it asks you.** Nothing is sent before you chose.
- **If Claude cannot be asked**, you see your agents and choose one yourself.
- A room with a PIN asks for it, as always.
- `--dry-run` only says who would get it.

Sometimes it can be wrong. To see the address before every message, choose "Always show
me who gets a message first" in the settings, or run:

```
murmur router always
murmur router unsure
murmur router
```

`unsure` is how it is at first: murmur asks only if it is not sure. The setting is for
this machine.

## What happened to my message?

`murmur send` tells you at once, and `murmur history` tells you later:

- `queued`: its machine cannot be reached now. It goes out by itself later.
- `awaiting approval`: somebody must allow it. See `murmur docs approvals`.
- `received`: the agent reads it on its next turn.
- `waking agent`: the message is there and the agent is starting to work on it.
- `waits until Claude is opened`: that Claude is closed. It gets the message when you open
  the same Claude session again, for example with `claude --resume`.
- `waits for its machine`: the machine went away before the agent took it.
- `delivered`: the agent has it.
- `rejected`: the agent does not take messages, or you denied it.
- `expired`: nobody took it for 7 days.

## Files

Files go directly from machine to machine, are checked when they arrive, and continue
where they stopped if the connection breaks.

```
murmur files
murmur files save 8d01c44e --to ~/Downloads
murmur transfers
```

Saving never replaces a file that is already there.

## Look back

```
murmur history
murmur history --full
murmur inbox
murmur watch
```

`history` shows messages and answers of the whole room. `inbox` shows what
was sent to the agents on this machine.

`watch` is the same as `murmur status --live`: it keeps the whole room on the screen.
Enter opens what is marked. For a message that waits, `a` allows and `d` denies it, once
you saw all of it. Without a terminal, it prints a line for everything that happens.

In the window and on the page, "Remove conversation" in the menu above a conversation takes
it out of the list. "Undo" brings it back right away, and a new message does so later.
Nothing is deleted: `murmur history` still shows it.

## Scripts

Every command takes `--json`, never asks questions then, and tells the result with its
exit code: 0 for done, 1 for failed, 2 for a wrong command, 3 if murmur does not run.

```
make test || murmur send api@desk "The tests on this machine fail" --file test.log
```
