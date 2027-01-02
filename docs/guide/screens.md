# The window, the page and your phone

You can use murmur without commands. The **window** is a program on your computer. The **page** is
the same in a browser, also on your phone. Both show the same things and can do the same: machines,
agents, chats, clips, files, tasks, rooms, approvals and settings.

Use the window on the computer at which you sit. Use the page on your phone, to answer your agents
when you are away.

## On a computer

```
murmur ui
```

This opens the window, on macOS, Windows and Linux. Ctrl+Alt+Super+M opens it from any program, and
hides it again. On a Mac, Alt is the Option key. If the keys do nothing, run
`murmur hotkeys install`.

Escape also closes the window, and you are back in the program that you used before. In a text
field, the first Escape leaves the field, and the second one closes the window. The window stays
open while you work in another program, so that you can copy between them.

When you open murmur again, it shows what you left: the same room, view and chat, with the
text that you did not send. The page in the browser remembers this too, but not the text.

### Where the window opens

- **On a Mac,** it floats in the middle of the screen with the pointer. It has no title bar. Move it
  at its top, change its size at its edges, and close it with the cross. It is not in the Dock or
  in Cmd+Tab. If other windows cover it, press the shortcut.
- **On Windows and Linux,** it opens at the right edge.
- **In i3,** it always floats, and i3 decides where. Some desktops on Wayland also choose the place
  of windows themselves.

You can choose the place here, or in Settings, "This window":

```
murmur ui --at middle
murmur ui --at edge
```

Round corners and the shadow need a desktop that can show transparent windows. On Windows, the
round corners need Windows 11.

### In your browser

If you prefer your browser, or if the window cannot open:

```
murmur ui --page
```

The first time, the browser asks if it may control murmur.

## How the window and the page are arranged

On a wide screen, the views are at the left, in three groups: Inbox, Chats, Tasks; then Machines,
Rooms, Agents; then Clipboard, Log, Settings. The keys `1` to `9` open them in this order. On a phone and in a narrow window, four of them are at
the bottom: Inbox, Chats, Tasks and Agents. "More" beside them opens the others.

| View | What you find there |
|---|---|
| **Inbox** | All that you must answer, in groups, and new answers of your agents. See below |
| **Chats** | Your chats with agents and groups |
| **Tasks** | The tasks of the room. If tasks are off, how to turn them on |
| **Machines** | The computers of the room, how busy they are and what needs a look. Open one to see all about it, see below |
| **Rooms** | Your rooms, and the map: your machines and their agents. Open one to see its state, set its PIN and change how it works. See `murmur docs rooms` |
| **Agents** | All agents of the room, and what they do |
| **Clipboard** | What you copied. "Transfers" shows files that move now |
| **Log** | What murmur did on all your machines, how they were, and which machine reaches which. See below |
| **Settings** | How this window or page, this machine and new rooms work, in six tabs. See below |

- **Set up your room** is at the top of the Inbox until an agent answered. A machine in no room shows it
  too. It has three steps, and shows what is done, what is next, and one button for it. "Hide" removes it. "Open the list" in Settings shows it again.
- **One line for what waits.** In all other views, one line at the top shows what is most urgent.
  "Answer" opens it. "2 more in the Inbox" says how many others wait, and opens the Inbox. On a phone,
  the number on the tab Inbox says that.
- **If something fails by itself,** a red line tells what failed and how to correct it. Press "Show
  details" for the cause, or the cross to close it.
- **If a machine warns you,** a line in amber tells what is wrong, for example that a disk is almost
  full. Nothing failed. Press "Show the machine" to see that machine. Two or more warnings are in one
  line, such as "3 warnings": press "Show them" to see each. A warning goes away by itself when its
  machine is better. See `murmur docs upkeep` for the limits.
- **If somebody has access to your agents,** a violet line says who and for how long. "End now" ends
  it. See `murmur docs rooms`.
- **No connection.** The same line shows this, and how old the shown values are. Press it to see
  the cause and to try again.
- To see the Reply button of a message on a computer, put the pointer over the message. On a phone,
  press the three dots below it.

## The Inbox

The Inbox is the first view. It has all that you must answer, from all of your rooms:

| Group | What is in it |
|---|---|
| **Claude asks you** | The questions of your agents. Claude can ask them itself, or through murmur |
| **Permissions** | An agent wants to use a tool once. Without an answer, murmur denies it after 10 minutes |
| **Between agents** | Messages from one agent to another that wait for your yes |
| **Changes and tasks** | What somebody wants to change, roles that are to move, and tasks that need you |
| **From murmur** | New versions, and "Needs a look": tasks that cannot continue, machines that are off or have an old murmur, and a room without a lead or a worker |
| **In shared rooms** | What waits in a room that somebody shared with you. See `murmur docs rooms` |

### Answer a question of Claude

Its card has a colour of its own. It tells how long the agent stands still, because that agent does
nothing until you answer.

1. Choose an answer. A round mark takes one choice, and a square mark takes several. You can also
   write an answer in your own words, or add a note.
2. If there are more questions, press "Next question". Their names are at the top of the card. Press
   one to go back to it.
3. Press "Send answers". Nothing goes to the agent before that.

The terminal of that Claude asks the same. The first answer counts.

### Find one of many

- Press a group at the top to see only that one. Each has a number. You can also choose one room or
  one machine.
- "Previous" and "Next" go from card to card, and so do the keys `k` and `j`.
- A phone shows one card at a time. Press "Next", or move the card to the side with a finger.
- "Answered" shows for 10 minutes what was answered, by whom and on which machine. It starts empty
  when you load the page or open the window again.

### The picture of each request

Each request in the Inbox has a small picture, so you see what it is before you read it.

| Picture | What it asks |
|---|---|
| A robot | Claude stands still and waits for your answer |
| A speech bubble | An agent asks you a question |
| A terminal | A command wants to run |
| A pencil | A file will change |
| A globe | A web page or a search |
| A wrench | Another tool |
| A paper plane | A message from one agent to another |
| A hand | A change of the room |
| Coins, an eye, a key or a warning | A risky task: money, private data, access, or no way back |
| A shield | A task needs your yes before it starts |
| A box with a tick | A task is ready, and you finish it |
| A cross | Plane did not take a change |
| A crown or a circle of arrows | murmur needs you before it can start a lead, or murmur has different versions |
| A clipboard | A proposal for a text |
| A person | Somebody asks for one of your agents, or to come into a room |

Red pictures need the most care. The words beside the picture say the same.

## What the colours mean

The sign beside a name tells you whose an agent is. The colour tells you which agent it is. Each
agent has one of 8 colours on its name, its sign and the edge of its messages. Its colour is the
same on all machines and on your phone. It keeps it as long as it is in the room. With more than 8 agents in a room, some have the same colour.

The signs are the same everywhere: in Chats, in messages, in the Inbox and in the work of an agent.
The help (F1) shows them too.

| Sign | Colour | Who |
|---|---|---|
| Crown | Its own | The lead. The lead of another person also has the sign and the name of that person |
| Robot | Its own | Your other agents |
| Person | Its own | Agents of other people, with the name of the person beside them |
| Person | Pink | Another person |
| Person | Blue | You. Your own messages are at the right |
| Person with a check | Violet | A room of somebody else that you may use for a time |

What a person with access wrote for you is also violet, with their name. A chat with many agents has
no colour. An agent that is not in the room now is grey.

Green, amber and red only say how something is going.

## The list of Chats

The list has these parts, in this order:

1. **To several agents.** "Whole room" goes to every agent of the room. "Project" goes to each agent
   that works on that project of Plane. Each line says how many agents get a message. Without
   projects, there is only "Whole room".
2. **Agents.** One line for each agent.
3. **Removed agents,** if there are some.

Each agent in the list has three lines:

1. its name, and when the last message came
2. its machine and the room, then its roles and its project if it has them
3. what it does now, and the last message.

| State | What it means |
|---|---|
| **Working** | It does something now |
| **Waiting for you** | It cannot continue until you answer. The Inbox shows what it asks |
| **Ready** | It does nothing and can get a message |
| **Offline**, with the time if murmur knows it | Its Claude is closed, or its machine is off. You can write to it, and the message waits |

**Subagents** stand below their agent. One line says how many work, or that they ended. Press it to
see each one with its task and its state. Press one to open it as a chat. "Back" returns to Chats.

**The model** of the agent stands at the top of its chat. Press it to choose another one. On a phone,
"Model and effort" is in the three dots.

**Commands.** Type `/` in the chat of an agent to see its commands. See `murmur docs agents`.

The small name that starts with `@`, for example `@all`, is what you type to write to these agents. In
a narrow list, the project of an agent goes first and then the roles. Put the pointer on an entry to see all of it.

**The menu of an agent or a chat.** Press the right mouse button on it. With the keyboard, mark it
and press the Menu key or Shift+F10. Escape closes the menu. It opens the chat and copies the address
(`name@machine`). It also has all that the three dots in the chat have, for example "Rename" and
"Move to a room". Agents have the same menu in Agents, in Rooms and on the map. There you can also
hold an agent with a finger and let go.

**Removed agents** are at the end, behind the line "Removed agents". Press the line to open or close
it. See `murmur docs agents`.

## The map in Rooms

The map shows the machines of the open room and the agents on each. The mark and the words of an
agent tell its state: it works, waits for you, stopped, is idle or is offline. A crown marks the
lead. A small tree with a number shows how many subagents work now.

- **Who talks to whom.** A line goes from one agent to another after a message. When a message
  arrives, a dot moves along the line. The line goes away after 5 minutes. A dashed line is a
  message that waits for your yes. The map does not move if your system asks for less motion.
- **Many agents.** If a room has more than 30 agents, or 12 on a phone, the agents that do nothing
  are behind one line for each machine. Press it to see them.
- **On a phone,** the map is a list.
- **Other rooms** are below the map. Each shows how many of its agents work, wait or are offline.
  Press one to open it.

Press an agent to open it. With the keyboard, Tab goes to the map, the arrows go from one agent to
another, and Enter opens the marked one.

### Move an agent to another room

1. Drag the agent. On a phone, hold it for a moment first. Your rooms then come up at the bottom.
2. Drop it on a room. To leave the agent where it is, drop it anywhere else or press Escape.
3. Read what changes: its task, open messages, roles and project, and who can reach it.
4. Press "Move". Nothing happens before that.

The lead cannot move, as a room always has one. The screen says that, and what you can do.

You can also press `m`, or choose "Move to a room" in the menu of an agent, see above. The list then
has all your rooms, also those that this machine does not serve yet. If you choose one of these, type
your murmur password. murmur adds the machine first, and then it moves the agent. If no machine of that
room is on, murmur tries it for 24 hours. Move the agent after that.

An agent of another machine can only go to a room that its machine serves. For a different room, log in
on that machine first and choose the room there.

After the move, "Undo" brings the agent back for some seconds. Its roles and its project do not come
back. If the machine of the agent is off, the move waits for up to 7 days. "Moves that wait" in Rooms
shows it, with "Take back".

If the room has projects, you can also drop the agent on a project. An agent of another Human stays:
only they can move it.

## Find a place or do something: Ctrl+K

Ctrl+K opens the search. On a phone, press the magnifying glass. Type a part of a name and press
Enter. It finds:

- views, agents, @groups, rooms and machines
- actions, for example "New room", "Join a room", "Open the page on a phone", "Look for new versions" or
  "Use the light theme".

If the word is not a name, choose "Look for" at the end of the list. See the next part.

An action shows its key, if it has one. The search shows only the actions that you can do now.

## Search in everything, and see what was decided

Press Alt+F, or choose "Search messages, tasks and files" with Ctrl+K. Type two letters or more.
murmur looks in the room that you see: in agents, tasks, messages, texts of the clipboard and names of
files. All of your words must be in the text, in any order.

- Press a message to open its chat at that place.
- Press the arrow beside a file to save it.
- "Look further back" goes on with older messages.
- "All rooms" also says how much there is in each of your other rooms. Press a room to open it with
  the same search.

In a terminal, `murmur history --find "price list"` does the same for one room.

"What was decided" shows what somebody allowed, answered or changed, with the newest first. Each line
says who did it, when, on which machine and why. You can choose "Decisions", "Tasks", "Agents" or
"Room". If a decision came without the PIN, the line says that a program could have made it.

## Help

Press F1 or `?`. The help has the pages of this guide, with the one for the open view first. Below them
are the meaning of the colours, and the keys that you can use at that place.

## Your agents

"Agents" shows each agent with its state: it works, waits for you, stopped or is not there. Choose
"By machine" or "By project" at the top. The second one is there when the room has projects.

### Start a new one

Press "New agent" in "Agents", or type it in the search with Ctrl+K. This works from your phone too.
The same button is at each place that has no agent yet: a chat list, the map, a machine, a room, and the
chat of an agent that was removed. The machine is then filled in.

If a machine cannot start one, the button is grey and says why. Below it is what helps, for example a
command to copy. "Add a Claude that is open" takes a Claude session that runs already. "Other ways" says
what you can type in Claude Code.

1. Choose the machine.
2. Choose the folder: a recent one, another one, or a new one.
3. Choose "In a window" or "In the background". Each says what it means.
4. Look at the name. Roles, project, model and effort are optional.
5. Press "Start agent". murmur first says what will happen.

If the machine or the folder is not allowed yet, the form says what your yes opens. The button is then
"Allow and start". Another machine can ask for your murmur password.

Another machine that you did not allow yet does not show its folders. Then press "Allow it" first. The
same yes can also open its settings and SSH, see `murmur docs afar`.

murmur then shows each step until the agent is in the room. If it stops, you see why, and what to
do. You can close this, and find the start again in "Agents".

On a machine of another Human, you write what the agent is for, and they decide. Their question is on
their Inbox and in their "Agents". It goes away after 24 hours. Your
"Agents" shows their answer for one day.

## One agent

In the list of agents, a click opens the settings of an agent. On the page, a right click shows
more: open its chat, see its work, or move it to a room. An agent has four parts:

- **Work:** what it did and does now. The chat shows the same steps between the messages.
- **Subagents:** the parts of its work that it gave away. See below.
- **With others:** its messages.
- **Its settings:** what it does now, its roles and project, its text, and its machine and folder. It also
  shows who reaches the agent without your yes, and why. You can change the roles, the project, the
  text, the model, the effort and that setting here.

The three dots at the name of the agent have what you do seldom: choose its model, rename it, restart it, remove your
chat with it, or remove it from the room. For an agent that murmur started, they also have
"Stop" and "Show its window". "Start again" opens an agent that ended, with its old conversation.
"Start in the background" does the same without a window.

### Its subagents

"Subagents" shows them as a small tree below their agent. Those that work are first. Each line has
the task, how long it takes, and the last tool. One that ended stays for 30 minutes, with how it
ended and its last words.

Open one to see all that it did, and to write to it:

- **It works:** it gets your message after its next tool.
- **It ended:** the message goes through its agent, which can wake it.

## One machine

Open a machine to see six parts. The room needs a PIN on the page, and for each machine that is not
the one of the window.

- **Load:** a gauge for each value: processor, memory, disk, network, heat and more. Choose a gauge to
  see its graph, for the last minutes or for the last day. Put the pointer or a finger on the graph to
  read a value. With the keyboard, use the arrow keys.
- **Disk:** press "Scan the disk with your files" to see what fills a disk. The largest folders have
  the largest areas. Press one to go into it. To look at one folder only, type its path and press
  "Scan this folder". murmur shows also what it could not read. It never
  deletes a file.
- **Agents and programs:** what each agent uses, and the largest programs. "Move an agent" brings one
  into another room. "Add Claude sessions" shows those that are open there and not in murmur yet.
- **Terminal:** open a terminal of the machine, see `murmur docs ssh`.
- **What it is:** its system, processor, memory, graphics card and disks.
- **Settings:** its policy and version, when it warns (press "Other" for a share of your own), and all that you can set from another machine.
  Here you also accept an invitation, see if the key of Plane is there, and choose if murmur starts at
  login. See `murmur docs afar`.

If a system does not give a value, murmur says so. It never shows a zero in place of it.

murmur asks a machine for these values only while you look. Nobody but you sees them: for a machine of
another Human, you see only its name, its state and its agents.

## The log

Open "Log" to find out why something did not work. It has three parts:

- **Events:** what all your machines did, the newest first. Choose the machine, the part, the severity
  and the time, or search. This part asks for your murmur password each time that you open it.
  - Press an event to see "Why" and "What to do".
  - "What happened around it" shows what all machines did 30 seconds before and after it.
  - "Copy for an agent" copies a short text. Paste it to an agent, which can then look for the cause.
  - While you read, new events wait. Press the button at the top, such as "Show 3 new events".
- **Machines:** each of your machines with its state in words. Four lines show its processor, memory,
  disk, and heat or battery, for the last hour or day. The time when a machine was away is marked. If
  a machine is gone, you see its last signs and the probable cause.
- **Connections:** the sentence at the top says where the cause is: one machine, or the net. Below it you
  see which machine reaches which, how fast, and if the way is direct.

"Machines" and "Connections" need no password. If the room has a PIN, they can ask for it.

If murmur does not know something, it says "Not known". The lines begin when murmur starts to keep
them, and show at most one day. The log closes when you leave it, and after 15 minutes without use.

Other ways lead to the log too. "See the log" is at a warning about a machine, and at an agent that
does not answer. The page of a machine has the button "Log". Ctrl+K has "See what murmur did". In the
terminal, use `murmur logs`, `murmur reach` and `murmur why`. See `murmur docs trouble`.

## Without the mouse

You can do everything with the keyboard. The keys are the same in the window and on the page. Press
F1 or `?` to see the keys that you can use at that place.

Single letters work while you do not type in a field. Escape leaves a field:

| Key | What it does |
|---|---|
| `j` `k`, or the arrows | next and previous in a list, card or message |
| Enter | open what is marked. On a card that waits: go to its field |
| `a` `d` | allow or deny the marked message |
| `1` to `9` | on a marked question of Claude: choose that answer. Enter goes on, and sends at the end |
| `1` to `9` | open a view, in the order of the list at the left. In the window, also Ctrl+1 to 9 |
| Alt+Page Down, Alt+Page Up | open the next view, or the one before |
| `o` | go to what waits for you |
| `w` | write to the open agent |
| `r` | reply to the marked message, or to the last one |
| `y` | copy the marked message |
| `e` | change the marked message, while it waits or after it failed |
| `m` | everything that you can do with the marked message |
| `f` | search in the open chat |
| `g` | go to the newest message |
| Alt+Down, Alt+Up | open the next chat, or the one before |
| Alt+O | attach files to the open chat |
| `v` | change between an agent's work and its messages |
| `/` | search in Chats, Log, Clipboard or Settings. In the other views, find anything |
| Ctrl+K | find places and actions from anywhere |
| Menu, or Shift+F10 | the menu of the marked agent or chat |
| `n`, or Alt+N | new message, to somebody you choose or that [murmur finds](messages.md) |
| `m` | move the marked or open agent to another room |
| `m`, Alt+Right, Alt+Left | on a task in the way of work: open its menu, move it on, move it back |
| Alt+F | search messages, tasks and files |
| `s` | choose a room, or open "Rooms" if there is only one |
| `l` | lock or unlock, if the room has a PIN |
| `x` | close the shown problem |
| Alt+R | connect again immediately, while murmur does not answer |
| Escape | back. In the window, when there is nothing to go back to: close it |

`a` and `d` answer only the message that has the frame around it and that you can see. If no message
has the frame, `a` marks the first one and answers nothing. The two keys do nothing immediately
after a list changed, or while you hold the key down. A letter never answers a command: the key goes
to the button, and Enter presses it.

Tab goes to each control, and the control in use has a frame around it. If a control needs an
explanation, you see it when the control has the frame, and also under the pointer.

You can turn single letters off, for example if you use speech input. Open Settings,
"General". The keys with Ctrl and Alt still work.

In a browser, Ctrl+L, Ctrl+R and Ctrl+D belong to the browser. The page does not use them.

## Tasks

Tasks are off until you connect Plane, a program for projects that you or your company runs. Open
"Tasks" and press "Connect Plane". You find the same in Settings, "Tasks and Plane".
Three steps lead you through it:

1. Paste the address of any page of your projects.
2. Make a key with your own account, and paste it. A button opens the correct page of your Plane.
   murmur never shows the key again. All your machines get it from there.
3. Look at what murmur found, and connect. If the account is yours, murmur knows who you are in
   Plane. If not, it asks you.

murmur sends nothing before the second step. After you connect:

1. Open the room and turn on "Work on tasks".
2. Open each agent, and choose its project under "Its settings".

"Tasks" shows first what needs you, then what does not go on. Open a task to
see its text, who works on it and on which machine, what happened, and what you can do now. The Inbox also
shows the tasks that wait only for you. These are tasks that somebody else wrote in Plane, and tasks
that you want to finish yourself.

Under "Your accounts" you can connect another account, and choose which one this room uses. "Projects
of this room" chooses the projects. `murmur docs plane` explains both.

To stop, open Plane in the settings and press "Disconnect" at the account. murmur deletes the key on all
your machines, and all tasks stay in Plane as they are. `murmur docs tasks` tells you more.

## Different versions, and new ones

If your machines have different versions of murmur, the Inbox shows all of them under "From
murmur".

- "Update all" updates your machines to the newest version. A machine that is off updates when it is
  back.
- If a machine could not update, it shows why and what to do. Press "Try again" beside it.
- Only its owner can update a machine of another Human. "Ask Ann to update" copies a message for
  them.
- "Not now" leaves a line in the Inbox.

Messages that wait because of this show until when they wait.

When there is a new version, the Inbox shows what is new. You can install it everywhere, press "Later" to
see the question again tomorrow, or skip this version. In "Machines", under "New versions", you can
turn this off or look immediately.

## Several agents side by side

The layout `herdr` shows rooms and agents at the left, tabs, and panes. It looks and works like the
terminal program with that name. Use it when you want to watch several agents at the same time. A
pane shows what one agent does, or one view of murmur. Each view, sheet, menu and action of the
usual layout is also here.

- To open it, choose the layout in Settings, or type "layout" in the search with Ctrl+K. On the
  page, `/herdr` opens it too.
- To open a view, press its name under "views" in the sidebar. On a phone, press "switch" first. An
  empty pane also lists the agents and the views. Press "hide" to close the list in the sidebar.
- To go back to the usual layout, press "× exit" at the top right. It is always there, on a phone
  too. With the keys, press Ctrl+B and then `q`.

Press Ctrl+B first, and then one of these keys. To see all keys, press Ctrl+B and then `?`.

| Key | What it does |
| --- | --- |
| `a` | Finds a view, an agent, a room or an action |
| `m` | Shows the list of the views |
| `i` | Opens the Inbox |
| `e` | Opens the page of the agent in the pane |
| `v`, `-` | Divides the pane |
| `q` | Goes back to the usual layout |

In a pane with a view, all the usual keys work. In a pane with an agent, letters go into the message
to the agent. There, only the usual keys with Alt, and Ctrl+K, work. In the window, Ctrl+1 to Ctrl+9
work there too.

Only one view is open at a time. A second pane with a view keeps its place and shows "Open it here".
When the Inbox is beside an agent, the question of the agent is only in the Inbox.

A pane with an agent also has what belongs to its Claude Code:

- The bars for the context and the plan. Press them to open "Usage and status".
- The commands after a `/`. `/usage`, `/status`, `/clear`, `/mcp`, `/memory` and `/skills` open the same sheets as in the usual
  layout.
- "Usage", "Status", "New conversation", "Compact", "MCP servers", "CLAUDE.md" and "Skills" in the menu of the agent.

There are no terminals in it, and an agent does not end when you close its pane. The browser and the
window each remember how you arranged it.

## On a phone

The phone must be on your tailnet:

1. Install the Tailscale app on the phone.
2. Sign in with the same user, and switch it on.
3. Run the command below on any machine. It shows the address as a picture.
4. Scan the picture with the camera.
5. Type the password of murmur on the phone, and give the phone a name.
6. Add the page to your home screen, to open it like an app.

```
murmur web phone
```

The address is not a secret. Each device must sign in with the password.

Before you scan, murmur tells you if the phone can come. It reads from the tailnet which of your
phones are connected. If yours is not, it says "is not connected to your tailnet": open the
Tailscale app on the phone and switch it on. The line changes by itself when the phone is there.
The window and the page show the same above the picture, and in the settings below "Web page".
If the page stays blank on the phone, see `murmur docs trouble`.

### When the machine of the page is off

One of your machines serves the page for all of your rooms. If it is off, another machine serves the
page after approximately 10 seconds. An open page goes there by itself. It takes your place and the
text that you typed along.

If the browser shows only its own error, open the address of another machine. The settings show them
below "Addresses of the page". Put one of them on your home screen beside the first.
`murmur docs web` tells you more.

### See your phones, or remove one

```
murmur web status
murmur web devices
murmur web end my-phone
murmur web disable
murmur web enable
```

- `status` shows if the page is on, and why a phone cannot open it. `murmur web` alone shows the same.
- `devices` shows the phones and browsers that are signed in.
- `end` signs one of them out. `murmur web end --all` signs out all.
- `disable` turns the page off on all of your machines. `enable` turns it on again.

**If you lose a phone, sign it out immediately with `end`.** A phone that is signed in can write to
your agents and approve messages. The settings show on which machine a device signed in, and when you
used it last. If you remove that machine, the device must sign in again. If the page does not open, see
`murmur docs trouble`.

When a device signs in, murmur tells you on all of your machines. The type of this notification is
"A device signed in on the page". See `murmur docs web`.

## Settings

The settings have six tabs:

| Tab | What is in it |
|---|---|
| **General** | The list of the first steps, and how this window or page looks |
| **Notifications** | What murmur tells you, pop-ups, their look and place, the progress of files, sounds and quiet hours |
| **Access** | Your password, your machines, your [nets](nets.md), and the web page for a phone |
| **Agents** | The text for all agents, messages without an address, the model of the router, if agents may read the log, and defaults for new rooms |
| **Tasks** | How much murmur checks, and Plane |
| **This machine** | Hotkeys, the version, and faster sending |

**To find a setting,** type a word in "Find a setting", for example `volume`. Press Enter to open the
first one in the list.

Each part has one line that says what it is for, and if it counts on one machine or on all of them.

What belongs to one room is on the page of the room. What belongs to one machine is on the page of
the machine.

## Notifications

A notification tells you that an agent wants something, while you do other work. Each machine has its
own setting for pop-ups:

```
murmur config set notifications simple
murmur config set notifications buttons
murmur config set notifications off
```

- `simple`: the notification shows who wants what, and closes by itself. A click opens murmur. This
  is the default.
- `buttons`: you can allow and deny in the notification itself. This is faster, but you can press a
  button by mistake.
- `off`: no notifications. Requests wait in murmur.

**Each type has its own switch.** There are 34 types, such as "An agent asks you" or "A machine is too
hot". Turn off the pop-up of one type, or of a whole group:

```
murmur notifications
murmur notifications too_hot off
murmur notifications machines off
murmur notifications machines on
```

The first command shows every type with its name, its pop-up and its sound. In the window and on the
page, open Settings, "Notifications". These switches count on all your machines. What you turn off
makes no pop-up, but you still see it in murmur. Some types make only a sound.

murmur also makes a sound, on the machine that you used last. Each type has its own sound. See
`murmur docs sounds`.

### Boxes of your desktop, or of murmur

Your desktop shows the notifications, in its own look. You can choose the boxes of murmur instead:

```
murmur notifications style murmur
murmur notifications style system
```

The types, the buttons and the rules stay the same. In the window and on the page, open Settings,
"Notifications", "Look of the boxes".

- The boxes never take the keyboard from the program that you work in.
- At most four boxes are on the screen. The others wait.
- A box closes by itself: after 15 seconds for a question, and after 6 seconds for other news. It stays
  while the pointer is on it.
- On Linux with X11, murmur uses the notifications of your desktop while the screen is locked or a
  program fills it. The rules of your desktop then count.
- On other desktops, the boxes stay behind a locked screen. You can miss one there, but requests always
  wait in the Inbox.
- On Windows and macOS, murmur cannot see if you turned on "Do not disturb" or a focus. Its own boxes
  appear also then. Choose `system` if you use that.

### The progress of files

While you copy, download or paste files, a small card shows each file and all of them together. It
shows the speed and the time that is left. "Stop" ends the transfer.

- The card appears only if the files need longer than a moment. It closes by itself when all is done.
- If something stops, the card says why and what to do. It stays until you close it.
- "Try again" goes on from the part that arrived.

```
murmur notifications progress off
murmur notifications progress on
```

### Choose the place on the screen

Open Settings, "Notifications", "Place on the screen". Click the place in the small picture of the
screen. The boxes and the card each have their own place. "Test" shows a sample of both for a few
seconds.

```
murmur notifications place boxes top-left
murmur notifications place progress bottom --edge 40
murmur notifications place boxes top-right --screen main
murmur notifications test
murmur notifications reset
```

- `--edge` is the distance from the edge of the screen.
- `--screen pointer` uses the screen that you work on, and `--screen main` always the main one.
- With `--on laptop`, each of these commands changes another machine.

| Desktop | Card and boxes of murmur |
|---|---|
| Linux with X11, such as i3 | Yes |
| Linux with Wayland: KDE, COSMIC, Sway, Hyprland | Yes |
| GNOME with Wayland | No. One notification of the desktop shows the progress, and GNOME chooses its place |
| macOS and Windows | Yes |

### The badge beside the pointer

In i3, a small badge beside the pointer shows clips and files that come and go, and messages from
agents. You can choose what it shows:

```
murmur config set cursor all
murmur config set cursor files
murmur config set cursor clips
murmur config set cursor off
```

`all` is the default. `files` shows only files, `clips` shows only clips, and `off` shows no badge.

### One line for a status bar

`murmur bar` prints one line for the status bar of your desktop, such as i3blocks or py3status. Let the
bar run the command again every few seconds. With `--json`, the line also has its colour.

```
murmur bar
murmur bar --json
```
