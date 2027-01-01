# Context texts: tell your agents how to work

A context text tells agents what they have to know and how they have to work. Your agents read
these texts at their start. You need no file in a project for that.

```
global text        for all of your agents, in all of your rooms
 └─ room           for the agents of one room: purpose, done means, rules
     └─ agent      for one agent
```

Each agent gets the texts in this order. If two texts disagree, the later one wins: the text of
the agent comes before that of the room. The text of the room comes before the global one. What
you say to an agent directly comes before all of them.

A text gives no agent a right. Your approval settings and your rules in Claude Code still count.

## Write a text

In the window and on the page, open one of these. Each has the button "Open the text":

- **For all agents:** Settings, "Text for all agents".
- **For a room:** Rooms, the room, "What it is for", "Rules".
- **For one agent:** the agent, "Its settings", "How it works".

The editor has the text at the left, and what helps you at the right. On a phone, these parts are
behind tabs:

- **Text.** Write here. Below it you see the length, what the text costs, and when it counts.
  Press "Save" or Ctrl+S.
- **Claude helps.** Say what you want, and see what the proposal of Claude changes.
- **What counts.** All texts that one agent gets, in their order. The lower one wins.
- **Versions.** Who wrote each text, where and when, and the way back.
- **Proposals.** What agents and other people propose. You see it only if there is something.

What you did not save stays in the window, also after you close it. The page asks before it closes.
If somebody saves another text while you write, you see both and choose one.

In a terminal:

```
murmur context
murmur context edit global
murmur context edit room
murmur context edit api@desk
murmur context set room --file rules.md
```

- `murmur context` alone lists all texts, and says who wrote them.
- `edit` opens your editor. murmur takes the one that `$VISUAL` or `$EDITOR` names. Close the
  editor to save the text.
- `set` takes the text from the command, from a file, or from standard input. An empty text
  removes what is there.
- `murmur context set room` and `murmur room set rules` change the same text. A template of the
  room changes it too.

A text has at most 4000 characters. Say what the agent cannot find out itself. For example:

```
murmur context set review@desk "You review Rust code. Read the whole change first. Run the tests. Never push."
```

You can do this on each of your machines. The global text is the same on all of them. If a
machine is off, it gets the text when it is back.

## When does an agent get it?

- **A new Claude session** gets the texts at its start.
- **A session that is open** gets a changed text on its next turn. It does not stop its work.
- **A Claude that murmur starts** has the global text and the text of the room in its system
  prompt. It gets its own text, and each change, as the others do.
- **A subagent** gets them only if you want that. It costs tokens each time that one starts:
  `murmur context subagents on`.

The editor says below the text who gets it now, and who gets it at the next start.

To see exactly what one agent gets, open "What counts", or use:

```
murmur context show api@desk --as-read
```

If the texts are too long together, the longest ones are cut. murmur marks each cut. The agent
can read the whole text with the tool `context`.

murmur gives these texts to Claude as information at the start of a conversation. Claude follows
them well, but it can make mistakes. If something must never happen, forbid it in the settings
of Claude Code.

## Let Claude help you

In the editor, open "Claude helps". Say what you want and press "Ask Claude". Removed lines are
crossed out, and new lines have a plus. "Use this text" puts it into the editor, where you can still
change it. You can also say what to change and ask again. In a terminal:

```
murmur context help-me api@desk "It reviews Rust code and never pushes"
murmur context help-me room "Rules for a small web shop" --facts
murmur context help-me api@desk "Describe this project briefly" --folder
```

1. Say what you want, in your own language.
2. Read the text that Claude proposes.
3. Save it, say what to change, or change it yourself in your editor.

- Claude gets the present text and your words. With `--facts` it also gets the names, roles and
  projects of the room.
- With `--folder`, Claude can read the folder of the agent. It cannot change it. Files that
  usually hold passwords and keys stay closed.
- If that folder is on another machine, Claude runs there. For this, that machine must allow new
  agents: run `murmur agents allow-start on` on it once. The room must have a PIN.
- murmur saves nothing before you say so, and your agents hear nothing about it.
- This uses your login and your Claude plan. If this machine has no Claude Code, another
  machine of yours helps. It must allow new agents too.

## Go back to an older text

murmur keeps the last 20 versions of each text, with who wrote them, when and where. In the editor,
open "Versions" and choose one. You see what it would change, and "Go back to this". In a terminal:

```
murmur context show room --versions
murmur context back room
murmur context back room --to 1a2b3c4d-17
```

Without `--to`, you get the version before this one. If two machines write at the same time, the
later text counts. The other one stays in the list, and murmur tells you.

## What agents can change

An agent cannot change these texts. It can propose a text with a reason, and you decide. The
proposal waits in the Inbox. Press "Look at it" to see the reason and what would change. Then accept
it, change it first, or say no. In a terminal:

```
murmur requests
murmur requests accept 1a2b3c-9
murmur requests accept 1a2b3c-9 --edit
murmur requests deny 1a2b3c-9 "This is only true for one project"
```

You see the present text, the proposal, and the whole text after your yes. `--edit` lets you
change it first. The agent hears your answer on a later turn.

## With other people in the room

- **The global text** is only for your agents. Nobody else in the room sees it.
- **The text of the room** belongs to the owner of the room. All agents in the room get it, also
  those of invited people. For their agents, the texts of their own Human come first.
- **The text of an agent** belongs to its Human. Others cannot read it, unless you share it:
  `murmur context share api@desk on`. In the editor, this is in the menu with the three dots.

You cannot change the text of an agent that belongs to somebody else. But you can ask. Open the
agent, "Its settings", "Open the text", and write your proposal and the reason. In a terminal:

```
murmur context propose web@laptop "Answer me in English" --why "I read no French"
murmur context propose web@laptop --instead --file web.md --why "We agreed on this today"
murmur requests withdraw 1a2b3c-9
```

- Its Human sees who asks, and what would change. They accept it, change it first, or refuse it.
- You hear the answer in `murmur requests`. `withdraw` takes back your proposal. After the
  answer, it puts the answer away.
- Nothing counts before the yes. If the text changes meanwhile, murmur asks again.
- You can have one open proposal for each agent, and make 10 in one day.

## Good to know

- An agent that gets a new name keeps its text. An agent that moves to another room does not
  take its text along.
- For the global text, all of your machines need the same version of murmur.
- Do not write passwords or keys into a text. Your agents read it, and murmur keeps old versions.
