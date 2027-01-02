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
open the agent and then "Subagents". In the list of Chats, a line below the agent shows how many
there are. Press it to see each one.

## The model and the effort

The *model* is the Claude that an agent uses, for example Opus. The *effort* is how hard it thinks:
`low`, `medium`, `high`, `xhigh` or `max`. You can change both from every machine of yours, and from
your phone. It is the same for the lead.

In the window and on the page, press the model at the top of the chat. Or open the settings of
the agent, and press "Change" at "Model and effort". In a terminal:

```
murmur agents model api@laptop
murmur agents model api@laptop opus --effort high
murmur agents model api@laptop --usual
murmur agents model api@laptop haiku --subagents
murmur agents model api@laptop haiku --subagent a3f0
```

- The first command only shows what the agent uses. `--usual` goes back to what Claude Code uses there.
- **When it counts:** from the next step of the agent. Nothing stops.
- **What it costs:** a new model reads the whole conversation again once. That costs more than a usual
  step.
- **In the terminal of the agent,** the line at the bottom can go on showing the old model.
- **Subagents** use their own model, until you choose one for all of them or for one that runs.
- **If Claude Code is too old** (before 2.1.287), the agent has to start again. It keeps its
  conversation. murmur asks you first, and does it only while the agent does not work.
- If murmur did not start that Claude, it cannot start it again. It then tells you to type `/model`
  in the terminal of the agent.
- **New agents:** choose the model when you start one, or set one for all new agents of the room with
  `murmur room model opus --effort high`. `murmur room model` shows it.
- **The router** has a model too: `murmur router --model haiku --effort low`. The router
  of this machine uses the model from its next step. If its Claude Code is older than 2.1.287, the
  model counts from the next start. The router has no / commands.

## The commands of an agent

What you type after a `/` in Claude Code, you can also run from the chat of the agent: commands of
Claude Code, your skills, the commands of plugins, and the prompts of MCP servers.

1. Open the chat of the agent, and type `/`. The list shows the commands that this agent has now.
2. Type more letters, or use the arrows. Press Tab to take one. On a phone, tap it.
3. Add words if the command needs some.
4. Press Enter, or "Send".

The command stands in the chat with its state, and then with what it said. In a terminal:

```
murmur agents commands api@laptop
murmur agents run api@laptop /compact
murmur agents run api@laptop "/compact keep the API"
```

- **If the agent works,** the command runs when its turn is over.
- **Commands that do not run from here** stay in the list, with the reason and what to do in place of
  them. Most of them open a panel in the terminal.
- **A message that starts with a slash:** put a space before it. A path, such as `/etc/hosts`, is always
  a message.
- **If the conversation is another one by now,** nothing runs, and murmur tells you. Look at the chat,
  and run it again if you still want it.
- **If its machine cannot be reached,** the command does not wait. You keep your text.
- **If murmur does not know what came of a command,** it says so. It never runs a command twice by
  itself.
- This needs Claude Code 2.1.287 or newer on the machine of the agent.
- Only you can do this, with the PIN of the room. An agent cannot: text from an agent that starts with a
  slash stays text. A person with full access to the room can use it on your agents.

## Usage, status and a new conversation

Above the chat of an agent, and on its page, are small bars:

- **Context:** how full the context of the agent is.
- **5 h and 7 d:** how much of your Claude plan is used, in the 5 hours and in the 7 days. This is
  the use of your whole account. So all agents with the same account show the same value.

From 80 percent on, a bar gets another colour and a sign, and the words "nearly full". At 100 percent it
says "full". Press the bars to open "Usage and status". There you also see when each window begins
again, and how old the value is.

These things are in the menu with three dots, in the menu of a right click, and as a command in the chat:

| Menu | Command | What it does |
|---|---|---|
| Compact | `/compact` | A summary takes the place of the conversation. Words after it say what to keep |
| New conversation | `/clear` | The agent forgets this conversation, and begins an empty one |
| Usage | `/usage` | Shows the context, your plan and the cost |
| Status | `/status` | Shows the model, effort, folder, version, account and MCP servers |
| MCP servers | `/mcp` | Shows the MCP servers, and changes them |
| CLAUDE.md | `/memory` | Shows the files with instructions, and changes them |
| Skills | `/skills`, `/help` | Shows the skills and the commands |

In a terminal:

```
murmur agents compact api@laptop keep the API
murmur agents clear api@laptop
murmur agents usage api@laptop
murmur agents status api@laptop
```

- **A new conversation** keeps the agent in its room, with its name, roles, tasks and notes. If it is the
  lead, it stays the lead. murmur tells you first what stays and what is lost, and asks you.
- **If the agent works,** the new conversation begins when its turn is over.
- **Words after `/clear`** are the first thing that the agent reads in the new conversation.
- **The cost** is an estimate of Claude Code. On a plan you do not pay this amount.
- **If a value is not known,** murmur says why:
  - Claude did not answer yet, or a new window began. The next answer brings the value.
  - The agent uses an API key or a cloud provider. Then it has no plan.
  - Nobody is logged in to Claude on that machine. Type `/login` in the terminal of the agent.
  - The Claude of the agent does not tell murmur. Run `claude update` there, then restart the agent.
  - The machine is away. You see the last values, with their age.
- **The bars need no PIN.** The cost and the status need it.
- People with whom you share a room do not see your usage, your folder or your account.

## MCP servers of an agent

An MCP server gives an agent more tools. It is a program that runs on the machine of the agent, or a
service that gets what the agent sends to it. To see the servers of an agent, do one of these:

- Type `/mcp` in its chat.
- Choose "MCP servers" in the menu with three dots.
- Press "Open" in "Usage and status".

For each server, you see how it stands:

| State | What to do |
|---|---|
| Connected | Nothing. "Tools" shows what it gives to the agent |
| It connects | Wait a moment, then press "Look again" |
| Not connected | Look at its command, its address and its key. Then press "Connect again" |
| It needs a login | Press "Log in". murmur shows a command. Run it in a terminal on that machine, because it opens a browser there |
| Off | Press "Turn on" to use it |
| It waits for a yes | It came with the project. Claude Code asks you in the terminal of the agent, at its next start |
| Not known | Restart the agent. A server counts from the next start |

To add a server:

1. Press "Add a server".
2. Paste what the guide of the server shows: a `claude mcp add` line, or JSON. Press "Fill in the form".
   Or fill in the form yourself.
3. Choose for whom it counts: this folder, this project, or all folders of that machine.
4. Press "Go on". murmur shows the exact command or address.
5. Type your murmur password, and press "Save it".
6. Restart the agent. The server counts from its next start.

In a terminal:

```
murmur agents mcp api@laptop
murmur agents mcp api@laptop add db --env DB_KEY -- npx -y shop-db
murmur agents mcp api@laptop add prices --url https://shop.example/mcp --header Authorization
murmur agents mcp api@laptop paste
murmur agents mcp api@laptop edit db --env DB_KEY
murmur agents mcp api@laptop off db
murmur agents mcp api@laptop on db
murmur agents mcp api@laptop connect db
murmur agents mcp api@laptop login prices
murmur agents mcp api@laptop remove db
```

- **Keys:** Claude Code keeps them in its own settings on that machine. murmur never shows a key that is
  there, and does not write it into its log. To change a key, type a new one. An empty field stays as
  it is.
- **In a project,** a key cannot be in the file, because others get the file too. Use `${DB_KEY}`, and set
  that variable on each machine.
- **To test a server,** press "Connect again". The state and the chat show the result.
- **On, off and "Connect again"** need a running agent. They wait until its turn is over.
- **A server that you did not add,** such as one of a plugin, you can turn on and off here. You cannot
  change or remove it here.
- **To add or change a server,** the machine of the agent needs Claude Code 2.1.327 or newer. If it is
  older, murmur changes nothing and says so. Run `claude update` there, then try again.
- **If murmur was started from inside a Claude,** Claude Code takes no server from it. Nothing changes.
  Run `murmur service restart` on that machine, in a terminal outside of Claude Code.
- **If Claude Code refuses a change,** murmur puts the old server back, and shows what Claude Code said.
- **If the machine cannot be reached,** nothing changes. You keep what you typed.
- Only you can do this. An agent cannot, and a person with whom you share a room cannot.

## CLAUDE.md and the skills of an agent

Claude Code reads files with instructions at its start. To read or change them, type `/memory` in the
chat of an agent, or choose "CLAUDE.md" in the menu with three dots.

| File | For whom |
|---|---|
| CLAUDE.md for all folders | Each Claude of yours on that machine |
| CLAUDE.md of this folder | Everybody who has the project |
| .claude/CLAUDE.md of this folder | Everybody who has the project |
| CLAUDE.local.md of this folder | Only for you, in this folder |

1. Press "Open", or "Write it" if there is no such file.
2. Change the text, and press "Go on".
3. Type your murmur password, and press "Save it".
4. Restart the agent. The text counts from its next start.

In a terminal:

```
murmur agents memory api@laptop
murmur agents memory api@laptop project
murmur agents memory api@laptop project --edit
murmur agents memory api@laptop all --file my-rules.md
```

- **If you close the sheet,** your text stays until you close murmur or the page. murmur tells you that it
  is not saved.
- **If somebody changed the file meanwhile,** murmur does not write over it. Press "Show what is there now",
  and put what you need of it into your text.
- **If murmur cannot read a file,** because it is no text or longer than 256 kilobytes, it does not change it.

To see the skills of an agent, type `/skills` or `/help`, or choose "Skills" in the menu. The list has your
own skills, those of plugins and MCP servers, and the commands of Claude Code. Press "Use" to put one
into the chat. There you can add words, and send it. In a terminal:

```
murmur agents skills api@laptop
murmur agents run api@laptop /release
```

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

In the window and on the page, also on your phone, open "Agents" and press "New agent". Or press the
plus next to the name of a room: "Rooms" has one for each of them. The same in a terminal:

First, allow it once for each machine. murmur shows what this allows, and asks for the PIN. From
another machine, it also asks for your murmur password the first time:

```
murmur agents allow-start on --on laptop --folder ~/code
```

Then start as many agents as you want:

```
murmur agents start --on laptop --folder ~/code/shop --name api
```

This permission also lets murmur start a lead there, if the one of a room is gone. See
`murmur docs work`.

Did you give this permission before murmur started leads? Then murmur tells you once after the
update, on that machine. You find it in the Inbox, under Machines, and when you type `murmur`:

- **Keep:** the permission stays as it is.
- **Turn off:** no Claude starts on that machine any more, also not from your other machines. To
  allow it again, run `murmur agents allow-start on`.

murmur shows each step: the window is open, Claude runs, the agent joined. If it stops, murmur
says why and what to do.

- **Machine:** `--on` names it. Without `--on`, the agent starts on this machine.
- **Folder:** `murmur agents folders --on laptop` shows recent folders. Add a folder to look into
  it. `--create` makes a new one. In the window and on the page, press "Choose another folder". Open it
  there, or type its path. Without `--folder`, the agent works in murmur's own folder.
- **More:** `--role worker`, `--project SHOP` and `--model opus`. Each is optional.
- **Without a window:** `--no-window`. This works only on Linux with systemd.
- **With a window:** `--window`. You need it only if you turned the windows off.

To turn the windows off for all new agents, open Settings, Agents, and clear "Show a terminal window
for new agents". The command is `murmur config set agent-windows off`. One machine can differ: set it
on the page of that machine, or add `--on laptop`. "New agent" begins with this choice, and you can
still change it for one agent.

Good to know:

- If nobody is logged in at the desktop, no window can open. On Linux with systemd, the agent
  then runs in the background, and murmur says so.
- If the screen is locked, the window opens behind the lock.
- If Claude Code does not know the folder, it asks in the window if you trust it. Only you can
  answer that. murmur waits 10 minutes.
- If the agent wants to use a tool, it asks in the window and in murmur. The first answer counts.
- To choose the terminal, run `murmur config set terminal kitty` on that machine. `auto` lets
  murmur find one.
- To see the folders that you allowed, open the page of the machine and press "Show" beside "Folders
  for new agents". You can remove them there one by one, or type the path of one more.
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
says so, and you cannot send it again. "Start a new agent" in that chat starts one that can go on with
the work.

The lead stays in its room, as a room always has one. You can close its Claude. Then murmur chooses
another lead, and you can remove the old one. See `murmur docs work`.

## Machines

`murmur machines`, or `murmur machines list`, shows the machines in the room with their
versions. You can give a machine another name:

```
murmur machines rename laptop travel
```

To open a terminal on another machine, run `murmur ssh laptop`. An agent can ask you to run one
command there. See `murmur docs ssh`.

To remove a machine, see `murmur docs security`.

## Limits, and what an agent used

Nothing is limited until you set a limit. You can limit:

- how many agents work at once
- how many minutes an agent works without a word from you
- how many subagents it starts without a word from you
- how much of your Claude plan is used, in percent, in 5 hours and in a week

```
murmur limit
murmur limit list
murmur limit set --agents 3 --minutes 60
murmur limit set api@desk --minutes off
murmur limit clear api@desk
murmur limit go-on api@desk
```

- A limit of the agent counts before that of the room. That of the room counts before that of all rooms
  (`--all-rooms`). `off` means no limit there, and `usual` takes it from the next place.
- At a limit nothing is ended. The agent stops after its turn, and its messages wait. You and the lead
  hear which limit it is.
- What you write always arrives. It also starts the count of minutes and subagents again.
- `go-on` lets the agent go on once. The limit stays.
- Only you can set limits, never an agent.
- If Claude Code does not say how much of your plan is used, that limit does not count.

`murmur used` shows what each agent, task and project of the room used, and how full the context of each
agent is. The numbers are those that Claude reported. Where there is none, murmur says "Not known".

The cost is an estimate of Claude Code, and not a bill. On a plan you do not pay this amount. murmur
has no prices of its own. What a conversation cost before murmur saw it is not in the sum.

On the screens, open the room, then "Limits" or "Usage". For one agent, open "Its settings".
