# Messages and files

## Send

```
murmur send web@laptop "Is the login test green?"
murmur send web@laptop "This is what I see" --file screenshot.png
murmur send @shop "The API is frozen until Monday"
murmur send web@laptop "Yes, both sizes" --reply-to 3f9c2a-7
git diff | murmur send review@desk
```

- Your own message needs no approval, because you wrote it.
- The answer of the agent comes to `murmur ui` and `murmur history`.
- To attach several files, repeat `--file`. To answer an earlier message, use `--reply-to`
  with its ID.
- If the agent works with others for your task, they do not ask you about each message. To
  approve each of those messages, add `--ask-each`.

## To a subagent

An agent can start subagents for parts of its work. To correct one of them, write to it directly. In
the window and on the page, open the agent, then "Subagents". In a terminal:

```
murmur agents
murmur send api@desk "Look only at the tests" --to-subagent a3f09b1c
murmur send api@desk "Look only at the tests" --to-subagent explore
murmur send api@desk "Also check the page" --to-subagent a77c02de --through-agent
```

- `murmur agents` shows the ID of each subagent. The start of the ID, or of the kind, is
  enough if only one fits.
- Only you can write to your subagents. No other agent and no other person can. If the room
  has a PIN, murmur asks for it.
- The subagent gets your message after its next tool, or before it ends. The agent itself
  does not see the message, but the subagent can say something about it in its result.
- The message is text only, up to 7000 bytes. You cannot attach files.

The states are a little different here:

- `waiting`: the subagent did not use a tool yet. A long command can take some minutes.
- `delivered`: the subagent has it.
- `ended before it arrived`: the subagent ended first, and did not see the message.

If the subagent ended, add `--through-agent`, or press "Send through its agent" at the message. Then
murmur sends your words to the agent, and asks it to give them to the subagent. Claude Code lets the agent wake a subagent that ended.

The message is part of the chat with the agent. `murmur history` names the subagent.

## Without an address

Write what you want. murmur finds the room and the agent for it:

```
murmur tell "The search page is slow"
murmur tell "Use this logo on the invoices" --file logo.png
murmur tell "Fix the login" --dry-run
```

In `murmur ui` and on the web page, press `n` for a new message. Then choose "Let murmur
choose".

- murmur looks at **your agents in all rooms of this machine**. It also looks at what each
  room is for, and at your last messages. Agents of other Humans get a message only if you
  choose them.
- A small Claude on this machine chooses, with your Claude Code login. This takes a few
  seconds and uses a little of your plan.
- That Claude has no tools and cannot write to anybody. It only names the agent, and murmur
  sends your own words.
- **If murmur is not sure, it asks you.** It sends nothing before you choose.
- **If murmur cannot ask Claude,** you see your agents and choose one yourself.
- If the room has a PIN, murmur asks for it, as always.
- `--dry-run` only says who would get the message.

murmur can choose the wrong agent. To see the address before every message, choose "Always
show me who gets a message first" in the settings, or use the first of these:

```
murmur router always
murmur router unsure
murmur router
```

`unsure` is the default: murmur asks only if it is not sure. `murmur router` alone shows the
setting. It is for this machine. You can also choose the model of that Claude, see
`murmur docs agents`:

```
murmur router --model haiku --effort low
```

## The router

The router is a Claude that you can write to when you do not know which agent is right. It is in
no room, and it knows your agents in all rooms of your machines. It belongs to you and not to a
room. It is off until you turn it on:

- Window and page: Settings, "Let a router find who gets my messages".

```
murmur router on
murmur tell "The search page is slow"
murmur router chat
```

- **It hands your words on as they are.** The agent sees that the message is from you, and that it
  came through the router. It also sees a short note of the router that says why.
- **It tells you who got the message and why.** If it is not clear, it asks you. Answer in its chat.
- **It cannot decide anything.** It does not approve, change settings or give out tasks. It can
  read no files and run no commands. No agent can write to it.
- It starts when you write the first time. It uses your Claude plan while it runs.
- There is only one for all your machines. murmur chooses it and replaces it by the same rules as
  a lead. If its machine is off, or its Claude is closed or out of its limit, another of your
  machines takes over. No agent can have the name `router`.
- When you turn it on, you allow it to write to your agents in all your rooms. murmur does not
  ask for the PIN of a room for each message.

In the window and on the page, "Router" stands above the other chats while it is on. You can also
search for "Open the router". Its chat shows each message, the agent that got it, and the reason.

**If the wrong agent got a message,** press "Send elsewhere" in the chat, and choose another one.
The first agent loses the message if it did not read it yet. In a terminal:

```
murmur router agents
murmur router move 3f9c2a-7 api@desk
```

**When the router answers or asks back,** you get a notification, and the answer is in the Inbox
under "New answers". It stays there until you open the chat of the router. That it handed a message
on is no news: the agent that has the message answers you. To turn these notifications off, see "An
agent answered you" in the settings.

**While no router runs,** murmur finds the agent as in "Without an address". The same happens if you
turned on "Always show me who gets a message first", or if you use `--ask-each` or `--dry-run`. Such a message also stands in the chat of the router, with the
agent that got it.

**If it says "Cannot run",** its chat says why. Choose "Start it again", or run `murmur router on`.
`murmur router off` closes it. Its chat stays.

## What happened to my message?

`murmur send` tells you at once, and `murmur history` tells you later:

- `queued`: murmur cannot reach its machine now. The message goes out by itself later.
- `awaiting approval`: somebody must allow it. See `murmur docs approvals`.
- `received`: the agent reads it on its next turn.
- `waking agent`: the message is there, and the agent starts to work on it.
- `waits until Claude is opened`: that Claude is closed. To deliver the message, open the
  same Claude session again, for example with `claude --resume`.
- `waits for its machine`: the machine went away before the agent took the message.
- `delivered`: the agent has it.
- `rejected`: the agent does not take messages, or you denied it.
- `expired`: nobody took it for 7 days.

In the window and on the page, each of your messages shows its state in words. A message to a
group shows it for each agent. Press the state to see them.

## Take back, change or send again

In the window and on the page, a message that no agent has yet shows two words below it:

- **Edit** puts the text into the message field. Send sends the new text in place of the old
  one. Escape leaves the message as it is.
- **Take back** stops the message. The agent never sees it. The chat keeps it, and shows
  "Taken back".

If the agent already has the message, murmur says so and changes nothing. Write a new message
then.

A message that did not arrive says why: denied, rejected, or not delivered in time. Press "Send
again" to send the same text and files as a new message.

In a terminal, `murmur history` shows the ID of each message:

```
murmur messages edit 3f9c2a-7 "Use the new price list"
murmur messages take-back 3f9c2a-7
murmur messages again 3f9c2a-7
```

If you sent the message to a group, the ID of one copy means all of them. Agents that have the message
already keep it. An agent cannot use these commands for your messages.

If the room has a PIN, murmur asks for it for each of these, as when you send.

## Files

Files go directly from machine to machine. murmur checks them when they arrive. If the
connection breaks, they continue where they stopped.

```
murmur files
murmur files save 8d01c44e --to ~/Downloads
murmur transfers
```

`murmur files` shows the last 20, and so does `murmur files list`. For more, add
`--limit 50`. `murmur transfers` shows what moves now. When you save a file, murmur never
replaces one that is already there.

If several machines have a large file, each of them sends a part of it. If one of them is slow, the
others send more. You do nothing for this.

If a file did not arrive, "Transfers" shows it. Press "Try again" to continue where it stopped, or
"Stop" while it moves. Only the machine that gets a file can try again.

## The chat

Open an agent in Chats, or press "Message" at the agent.

- **Formats.** Messages show paragraphs, lists, tables, quotes and code. Code has a "Copy" button.
  murmur shows formats only. It never shows pictures from the internet and never runs anything.
- **Links** show where they lead. The name of an agent or the number of a task opens it.
- **Long messages** show their beginning. Press "Show the whole message" for the rest.
- **Files.** Press the paper clip, drop a file on the chat, or paste it. Press a file or a picture
  to open it. See "Look at a file and change it" below.
- **Pasted pictures and texts.** A picture that you copied, such as a part of the screen, becomes
  a file. A text of more than 20,000 letters also becomes a file. Press "Put it in the message" to
  have it as text again.
- **Before you send.** Each file has a card with its picture or icon, its name, kind and size.
  Press it to open the file. If a file cannot be sent, its card tells you why,
  and the message waits until you remove it.
- **Reply.** Your message then shows what it answers. Press the quote to go to that message.
- **Names.** Type `@` to see the agents, `@all` and the projects. Choose one with the arrows and
  Enter.
- **What is new.** A line shows where the new messages start. The chat opens there. If you
  read further up, a round button brings you to the newest one, and shows how many are new.
- **Messages between agents** have an outline on all sides and say "To another agent" or "From
  another agent". You see who wrote the message, who gets it, the machines and the room. Press the
  button in its corner to see the same message in the chat of the other agent.
- **Long talks between two agents** become one line with the number of messages. The last two
  messages stay open. New messages, and messages that wait for you, always stay open. Press the
  line to open the talk, and press it again to close it.
- **Steps.** Between the messages you see what the agent did, for example "Ran cargo test" or
  "Changed src/routes.rs, +3 −1". A check means that the step worked. "Failed", "Running" and "Waits for
  your yes" are in words. Press a step to see its input, its result, and the lines that changed. Equal
  steps that follow each other are one line. "Load earlier steps" shows more.
- **If there are no steps,** a line below the last message says why. For example, you see only the
  steps of your own agents. If the room has a PIN, murmur asks for it.
- **What the agent does.** The last line shows if it works, with its tool, or why it
  does not answer, what you can do, and who waits for it.
- **Search.** Press the magnifying glass above the chat, or `f`. Enter goes to the next
  message that has the words, and Shift+Enter to the one before.
- **What you did not send** stays in the field, for each chat.

## Look at a file and change it

Press a file in a message, on the clipboard, or on the card of a file that you did not send yet. It
opens in the window or on the page, on a computer and on a phone.

- **What you can see.** Texts, Markdown with its formats, code with colours, tables, pictures and
  PDF. Of Word, Excel and similar documents you see the text. If murmur cannot show a file, it
  says so, and you can save it.
- **Sound and video** play on the page. The window opens them in the program of your computer.
- **Other files of the message.** Use the left and right arrow keys, or the arrows below the file.
- **Size.** Press `+`, `-` and `0`, or the buttons below the file.
- **Search.** Press Ctrl+F. Enter goes to the next place, and Shift+Enter to the one before.
- **Change it.** Press "Edit". You can write in texts, Markdown, code and tables. On pictures and
  pages of a PDF you can draw, write, turn and cut. A page of a PDF becomes a picture.
- **When you are done.** "Attach to answer" puts the new file in your answer, and "Attach to message"
  in the message that you write. "Save a copy" puts it in your folder. The first file never changes.
- **Changes that you did not attach.** murmur asks before it leaves them.

murmur looks into texts, documents and PDF files in a separate process, away from your messages.

## Look back

```
murmur history
murmur history --full
murmur history --find "price list"
murmur history --limit 50
murmur inbox
murmur inbox api --all
murmur watch
```

- `history` shows messages and answers of the whole room. `--full` shows long texts in full.
  At its end, a page prints how to continue with `--before`.
- `inbox` shows what others sent to the agents on this machine. `--all` also shows messages
  that are delivered, rejected or expired. It takes `--limit` too.
- `watch` is the same as `murmur status --live`. It keeps the whole room on the screen.

In `watch`, Enter opens what is marked. If a message waits, read all of it first. Then `a`
allows it and `d` denies it. Without a terminal, `watch` prints a line for everything that
happens.

In the window and on the page, open the menu above a chat. "Hide chat"
takes it out of the list. "Undo" shows it again at once, and a new message shows it again
later. murmur deletes nothing: `murmur history` still shows the chat.

If you remove an agent, its chat closes, unless you began to write in it. You find it below
"Removed agents" at the end of the list.

## Scripts

Every command takes `--json`. It then never asks questions. The exit code tells the result:

- 0: done
- 1: it failed, or somebody rejected the message
- 2: the command is wrong or not complete
- 3: murmur does not run
- 4: nothing changed, because you answered no
- 130: you stopped it with Ctrl+C

```
make test || murmur send api@desk "The tests on this machine fail" --file test.log
```
