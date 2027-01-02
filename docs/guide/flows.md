# What you can do with murmur

This page shows every feature as a short story: what you want, what you do, and what happens.
Each part names the page with the details.

## The idea

murmur lets your Claude Code sessions work together on several machines. You stay in control.

```
you (the Human)
 └─ room              a private group
     ├─ machines      your computers. One can be in several rooms
     ├─ agents        Claude Code sessions. Each is in one room
     │   ├─ one lead  plans, and gives out the work
     │   └─ workers and reviewers
     └─ projects      from Plane. Each agent has none or one
```

- **You are the Human.** Only you approve messages, change policies and add machines.
- **A room** needs a lead and at least one worker. Then it is ready.
- **You** have one murmur password, for all your machines and rooms.
- **An agent** has an address, such as `api@desk`: the agent api on the machine desk.
- **A project** is only for tasks. You do not need Plane for messages.

You can do almost everything in three places: the window, the page on your phone, and the
terminal. In the stories, "Screen" means the window and the page. The names in the commands,
such as `api@desk` and `SHOP-12`, are examples.

## Start

Details: `murmur docs start`.

### Set up the first machine

I want to install murmur, so that my machine has a room.

1. Run the command to install murmur from `murmur docs start`.
2. Step 1: If Tailscale is missing, say yes and choose your network. Or do it yourself. Setup waits.
3. Step 2: Choose "Create a new room". Type a name and a password. Keep the password in a safe place.
4. Step 3: Choose "New agent" or "Add a Claude that is open", and send the first message.

```
murmur setup
```

The agent answers, so the room works. This machine serves the page.

### Add another machine

I want to add my laptop, so that agents on both machines can work together.

1. Install murmur on the laptop.
2. Choose "Log in with your murmur password", type it, and choose the rooms.

```
murmur join home
```

Both machines show each other in `murmur status`. In a script, setup needs no questions: see
`murmur docs start`.

### Finish the setup of my room

I want to know what is left to do, so that my agents can work together.

1. Open the Inbox. The list "Set up your room" shows three steps, each as done, now or later.
2. Press the button of the step that is next.
3. Press "Show all steps" to see what you can add later. Press "Skip" for what you do not need.

```
murmur setup
```

- Screen: a machine that is in no room shows the same three steps.
- Screen: "Hide" removes the list. "Open the list" in Settings shows it again.

The list leaves the Inbox when an agent has answered. Details: `murmur docs start`.

### See how things are

I want to see my machines and agents, so that I know what happens now.

- Screen: open the Inbox.

```
murmur status
murmur status --live
murmur concepts
```

`--live` stays on the screen, and you can answer there. `concepts` explains the words with
your own names.

### See how busy a machine is

I want to know how a machine is, so that I find out why it is slow.

- Screen: open Machines, then the machine.

```
murmur machines show laptop
murmur machines show laptop --live
```

### Find out why something did not work

I want to see what all my machines did at that moment, so that I find the cause.

1. Open "Log", and type your murmur password.
2. Choose "Warnings and errors", and press the event.
3. Read "Why" and "What to do". For more, press "What happened around it".
4. To let an agent look for the cause, press "Copy for an agent" and paste the text to it.

```
murmur logs --level warning --since 1h
```

Details: `murmur docs trouble`.

### See why a machine is gone, and who reaches whom

I want to know if one machine or the net is the cause, so that I repair the right thing.

- Screen: open "Log", then "Connections". The sentence at the top says where the cause is.
- "Machines" shows the last signs of a machine that is gone, and the probable cause.

```
murmur reach
murmur why laptop
```

### Find out what fills a disk

I want to see the largest folders of any of my machines, so that I can make space.

- Screen: open Machines, then the machine, then "Disk". Press "Scan the disk with your files".

```
murmur machines disk laptop
murmur machines disk laptop /home
```

murmur only looks, and deletes nothing. For another machine, the room needs a PIN. A machine also
warns you when a disk is almost full: see `murmur machines warnings`.

### Use a terminal of another machine

I want to type a command on another machine from my phone, so that I do not go there.

1. Open Machines, then the machine, then "Terminal".
2. The first time, press "Allow". Type the PIN and your murmur password.
3. Press "Open a terminal", and give the PIN.

```
murmur ssh laptop
```

Details: `murmur docs ssh`.

### Change a setting of another machine

I want to change a setting of any of my machines, so that I do not go there.

- Screen: open Machines, then the machine, then "Settings".

```
murmur machines allow on --on laptop
murmur config set notifications off --on laptop
```

The first command is necessary once for each machine. Details: `murmur docs afar`.

## Agents

Details: `murmur docs agents`.

### Add an agent

I want a Claude Code session to take part, so that others can write to it.

- Screen: press "New agent" where no agent is yet: in the Inbox, in Chats, in "Agents", on the page of
  a machine or a room.
- Screen: "Add a Claude that is open" finds the sessions of all of your machines.
- In Claude Code: type `/murmur api`.

```
murmur agents start
murmur room agents
```

This Claude session is now an agent, for example `api@desk`. murmur chooses the lead of the room.

If Claude Code does not know `/murmur`, add the plugin. `murmur plugin remove` takes it out
again.

```
murmur plugin install
```

### Start an agent on any machine

I want a new agent on another machine, so that I do not go there and type.

1. Once for each machine, allow it with the first command. This needs the PIN and your murmur
   password. On the machine itself, the PIN is enough.
2. Look for a folder with the second command.
3. Start the agent with the third command. A window opens on that machine.

```
murmur agents allow-start on --on laptop --folder ~/code
murmur agents folders --on laptop
murmur agents start --on laptop --folder ~/code/shop --name api
```

- Screen: open "Agents" and press "New agent". Choose the folder, then press "Allow and start".

The agent joins the room by itself. On the machine of another person, the third command only
asks that person.

### Stop such an agent, and start it again

I want to end an agent that murmur started, and continue its conversation later.

```
murmur agents stop api@laptop
murmur agents resume api@laptop
murmur agents window api@laptop
```

- Screen: open the agent, then press the three dots at its name.

"Start in the background" starts it again without a window. The last command shows an agent that runs
in the background in a window on its machine.

### Stop an agent, or take it out

I want an agent to leave, so that nobody writes to it.

- In Claude Code: type `/murmur off`.

```
murmur agents remove web@laptop
```

The lead stays, as a room always has one. Close its Claude first. Then murmur chooses another lead,
and you can remove the old one.

### Give an agent another name

I want a clear name, so that I know who does what.

- Screen: open the agent, press the three dots at its name, then "Rename".

```
murmur agents rename api@desk server
```

Its messages, tasks and settings stay.

### Watch an agent work

I want to see what an agent does, so that I notice problems early.

- Screen: open the agent, then "Work". On another machine this needs a PIN in the room.

```
murmur agents
murmur watch
```

### Restart an agent from another machine

I want to restart Claude from my desk, so that I do not go to the other machine.

1. On the machine of the agent, start Claude with the first command, not with `claude`.
2. Later, on any machine, run the second command.
- Screen: open the agent, press the three dots at its name, then "Restart".

```
murmur claude
murmur agents restart api@desk
```

The conversation continues in the same terminal.

## Messages

Details: `murmur docs messages`.

### Write to an agent

I want to give an agent work, so that it starts at once.

- Screen: press `n` or "New message", and choose the agent.

```
murmur send api@desk "Add expires_at to the answer"
```

The agent wakes up. Its answer comes to Chats and to `murmur history`.

### Write to a subagent

I want to correct one subagent, so that the agent does not have to stop.

1. Find the ID of the subagent with the first command.
2. Send your message with the second command.
3. If the subagent ended, use the third command. The agent then wakes it.

```
murmur agents
murmur send api@desk "Look only at the tests" --to-subagent a3f09b1c
murmur send api@desk "Look only at the tests" --to-subagent a3f09b1c --through-agent
```

- Screen: open the agent, then "Subagents", then the subagent.

The subagent gets the message after its next tool. murmur says if it ended before that.

### Use another model for an agent

I want a stronger model for one hard task, so that the agent does not have to start again.

1. Open the chat of the agent.
2. Press the model at the top, for example "sonnet, high". On a phone, use the three dots.
3. Choose the model and the effort. murmur shows what it means.
4. Press "Set".

```
murmur agents model api@desk opus --effort high
```

The agent uses it from its next step on. If its Claude has to start again for that, murmur asks you
first. See `murmur docs agents`.

### Run a command of Claude Code from the chat

I want to free up the context of an agent from my phone, so that I do not go to its terminal.

1. Open the chat of the agent, and type `/`.
2. Choose the command, for example `/compact`.
3. Send it.

```
murmur agents commands api@desk
murmur agents run api@desk /compact
```

You see in the chat when it runs, and what it said. If a command does not run from here, the list says
why, and what to do in place of it.

### See how much of my plan is left

I want to see the use of my plan while I work, so that I am not surprised by the limit.

1. Open the chat of an agent. The bars "5 h" and "7 d" are above the messages.
2. Press them, or type `/usage`.

```
murmur agents usage api@desk
```

You see the percent, when each window begins again, and how old the value is. The value is for your
whole Claude account.

### Begin a new conversation in an agent

I want an agent to forget an old subject, so that it has space for the next task.

1. Open the chat of the agent.
2. Type `/clear`, or choose "New conversation" from the three dots.
3. Read what stays and what is lost. Then press "Begin it".

```
murmur agents clear api@desk
```

The agent keeps its name, room, roles, tasks and notes. If it works, this happens when its turn is over.

### Give an agent a new tool with an MCP server

I want an agent to read my shop database, so that I do not copy data into the chat.

1. Open the chat of the agent, and type `/mcp`. Press "Add a server".
2. Paste the line from the guide of the server, and press "Fill in the form".
3. Press "Go on", and read which program runs.
4. Type your murmur password, and press "Save it". Then press "Restart agent".

```
murmur agents mcp api@desk add db --env DB_KEY -- npx -y shop-db
murmur agents restart api@desk
```

The list shows if the server is connected, and what to do if it is not. To test it again, press
"Connect again".

### Tell an agent how to work, for all its conversations

I want an agent to follow a rule of my project, so that I do not write it again and again.

1. Open the chat of the agent, and type `/memory`.
2. Press "Open" or "Write it" at "CLAUDE.md of this folder".
3. Write the rule, and press "Go on".
4. Type your murmur password, and press "Save it". Then press "Restart agent".

```
murmur agents memory api@desk project --edit
murmur agents restart api@desk
```

Each new Claude in that folder reads the rule.

### Write without an address

I want to write only what I need, so that I do not search for the correct agent.

- Screen: press `n`, and choose "Let murmur choose".

```
murmur tell "The search page is slow"
```

murmur finds the room and the agent, and sends your own words. If it is not sure, it asks you.

### Use another model for the router

I want the router to be quicker, so that my message goes out sooner.

- Screen: Settings, "Agents", "Messages without an address".

```
murmur router --model haiku --effort low
murmur router --usual
```

### See the address before each message

I want to see who gets a message first, so that none goes to the wrong agent.

- Screen: Settings, "Always show me who gets a message first".

```
murmur router always
murmur tell "Fix the login" --dry-run
```

### Let a router find the agent

I want to write to one place, and to talk about it when it is not clear who is right.

- Screen: Settings, "Let a router find who gets my messages". Then open "Router" in Chats.

```
murmur router on
murmur tell "The search page is slow"
murmur router chat
```

The router hands your words on and says which agent got them. To send a message to another agent,
press "Send elsewhere", or use `murmur router move`.

### Write to several agents

I want to tell all agents the same, so that everybody knows it.

```
murmur send @all "The API is frozen until Monday"
murmur send @shop "The tests are red on main"
```

`@shop` means all agents with the project SHOP.

### Send files

I want to send a picture or a folder, so that the agent sees what I mean.

- Screen: press "Attach files", or drop the file on the window.

```
murmur send web@laptop "Build it like this" --file design.png
murmur files
murmur files save 8d01c44e --to ~/Downloads
```

### Answer a message

I want to answer an earlier message, so that the agent knows what I mean.

- Screen: press Reply at the message, or `r`.

```
murmur send web@laptop "Yes, both sizes" --reply-to 3f9c2a-7
```

### Change or stop a message

I wrote something wrong, and the agent does not have it yet, so I want to change it.

- Screen: press "Edit" or "Take back" below the message. If it did not arrive, press "Send again".

```
murmur messages edit 3f9c2a-7 "Use the new price list"
murmur messages take-back 3f9c2a-7
murmur messages again 3f9c2a-7
```

### Find a message, a file or a task

I know some words, but not the room, so I want to look in all of them.

- Screen: press Alt+F, type the words, and choose "All rooms". Press a room to see what is in it.

```
murmur history --find "price list"
murmur history --find "price list" --room shop
```

### See what happened to a message

I want to know if a message arrived, so that I do not wait for nothing.

- Screen: the state is on each message.

```
murmur history
murmur inbox
murmur transfers
```

A message to a machine that is off waits. It arrives when the machine is back.

### Take back or change a message

I want to stop or correct a message that no agent has yet, so that nobody works on the wrong thing.

- Screen: press "Take back" or "Edit" below the message.

### Send a message again

I want to send a message again that did not arrive, so that I do not write it twice.

- Screen: press "Send again" below the message.

### Search in a chat

I want to find what an agent wrote, so that I do not read all of it.

- Screen: open the chat and press `f`, or the magnifying glass.

### Search in everything

I want to find a message, a task or a file, so that I do not have to know where it was.

- Screen: press Alt+F and type a word. Or press Ctrl+K, type it, and choose "Look for".

### See what was decided

I want to see who allowed or changed something, so that I can check it later.

- Screen: press Ctrl+K and choose "See what was decided".

## Approvals and questions

Details: `murmur docs approvals`.

### Allow or deny a message between agents

I want to decide if one agent may write to another, so that I stay in control.

- Screen: the Inbox shows the message. Press Allow or Deny.

```
murmur approvals
murmur approvals allow 3f9c2a-7
murmur approvals deny 3f9c2a-7 --note "Use the staging server"
```

### Let messages pass without me

I want agents that I trust to write freely, so that they do not wait for me.

1. Set a PIN.
2. Choose `auto` for one agent or for the room.

```
murmur pin set
murmur policy set auto @all
murmur policy why web@laptop --from api@desk
```

`ask` asks you, `auto` delivers at once, `inbox` does not wake the agent, and `block` rejects.

For an agent that came later, and to remove a setting:

```
murmur policy include web@laptop
murmur policy clear @all
```

### Let messages pass only for a time

I want agents to write freely while I eat, so that I need not remember to turn it off.

- Screen: open the room, and press "Set for a time" below the approvals.

```
murmur policy set auto @all --for 2h
murmur policy set auto web@laptop --until 18:30
murmur policy set auto @all --until-task SHOP-7
```

murmur tells me before the rule ends. Then what was set before counts again.

### Limit how much agents do without me

I want an agent to stop if I am away for long, so that it does not use my whole plan.

- Screen: open the room, then "Limits". For one agent, open "Its settings".

```
murmur limit
murmur limit set --agents 3 --minutes 60
murmur limit set api@desk --subagents 5
murmur limit set --all-rooms --five-hours 80
murmur limit clear
```

At a limit nothing is ended. The agent stops after its turn, and its messages wait. I find it in the
Inbox, and choose "Go on once" or "Change the limit":

```
murmur limit go-on api@desk
```

### See what agents used

I want to know which agent or task uses most of my plan, so that I can change how they work.

- Screen: open the room, then "Usage". For one agent, open "Its settings".

```
murmur used
```

It shows tokens, and how full the context of each agent is. The cost is an estimate of Claude Code, and
not a bill. On a plan I do not pay it.

### Approve each step of one task

I want to see every message of an important task, so that nothing happens without me.

- Screen: use the switch next to Send.

```
murmur send api@desk "Prepare the release" --ask-each
```

### Answer a question of an agent

I want to answer from any machine, so that the agent can go on.

- Screen: the Inbox shows the question with its answers. Choose one, or write your own.

```
murmur questions
murmur questions answer 3f9c2a-9 2
```

If Claude asks several questions at once, give one answer for each. Put several choices of one
question together with a comma. Put your own words in quotation marks:

```
murmur questions answer 3f9c2a-9 1 2,3 "call it Finch"
murmur questions answer 3f9c2a-9 1 2,3 "call it Finch" --note "1=only with a backup"
```

`--note` adds a note to one question. Without answers, the command asks you for each one.

### Start agents without a window

I want agents to work in the background, so that no window is in my way.

- Screen: open Settings, Agents. Clear "Show a terminal window for new agents".

```
murmur config set agent-windows off
murmur config set agent-windows on --on laptop
```

The first command is for all of your machines, the second for one. A machine that cannot run an agent
without a window opens one in any case.

### Decide about a change

I want to see the effect of a change first, so that no agent gets more freedom by surprise.

- Screen: the Inbox shows "asks for a change". Press "See what it does".

```
murmur requests
murmur requests accept 3f9c2a-7
murmur requests deny 3f9c2a-7 "Ask me again on Monday"
murmur requests withdraw 3f9c2a-7
```

The agent that asked gets your reason. `withdraw` puts away an answer to a text that you proposed.

### Allow a tool for a lead without a terminal

I want to see the command first, so that a Claude in the background does nothing dangerous.

- Screen: the Inbox shows the whole command. Allow or deny it.

Your yes counts for this one time, and needs the PIN. After 10 minutes, murmur denies it.

## The lead and the room

Details: `murmur docs work`.

### Give one large task to the lead

I want to write one message, so that several agents do the work.

```
murmur send api@desk "Release 2.4. Tell me when all is done."
```

The lead splits the work, gives out the parts, checks them, and gives you one answer.

### See who leads

I want to know who leads the room and why, so that I understand who plans the work.

- Screen: open the room, then "The lead".

```
murmur lead
```

murmur chooses the lead and its machine by itself. You cannot choose, move or remove it.

### Let the work continue when the lead is gone

I want the work to continue when the lead is gone, so that I do not have to watch it.

You do nothing. After 3 minutes, murmur gives the lead to another agent or starts a new one.
murmur starts one only if the room has a PIN and a machine allows it. Allow it once:

```
murmur pin set
murmur agents allow-start on --on laptop
```

To see who leads and why it changed, and to read the notes of the leads:

- Screen: open the room, then "The lead".

```
murmur lead
murmur lead --notes
```

If murmur needs you for a start, the Inbox says it once, with one button.

Details: `murmur docs work`.

### Say what the room is for

I want to write a purpose and rules once, so that all agents follow them.

- Screen: open the room, "What it is for".

```
murmur room set purpose "Everything that customers see in the shop"
murmur room set rules --file rules.md
murmur room set language ro
```

### Tell all of my agents how to work

I want one text for all of my agents, so that I do not repeat myself in each room.

```
murmur context edit global
murmur context
```

Each agent gets the text on its next turn, on all of your machines. Details:
`murmur docs context`.

### Make an agent a specialist, with help from Claude

I want an agent that only reviews, so that it does this well.

1. Say what the agent has to do, in your own words.
2. Read the text of Claude. Save it, or say what to change.

```
murmur context help-me review@desk "It reviews Rust code and never pushes"
murmur context show review@desk --as-read
```

The second command shows exactly what the agent gets.

### Put back an older text

I want the text of yesterday again, because the new one was worse.

```
murmur context show room --versions
murmur context back room
```

### Ask for a change of an agent of somebody else

I want the agent of a colleague to write in English, so that I understand it.

```
murmur context propose web@laptop "Write to me in English" --why "I read no French"
murmur requests
```

My colleague decides. I see the answer in `murmur requests`.

### Use a template

I want a room that is set up well, so that I do not begin with empty texts.

- Screen: open "Rooms", then the room, then "What it is for".

```
murmur room template
murmur room template use build
murmur room new shop --template build
murmur room template save books
murmur room template export books books.json
```

`save` keeps the texts of this room. `export` writes them to a file for somebody else, who uses
`import`.

### Choose who does tasks and who checks them

I want workers and reviewers, so that nobody checks their own work.

- Screen: open the agent, "Its settings".

```
murmur room role api@desk worker
murmur room role web@laptop reviewer
```

## Plane and tasks

Details: `murmur docs plane` and `murmur docs tasks`.

### Connect Plane

I want murmur to use my Plane, so that agents take their tasks from there.

1. Make a key in Plane, with your own account.
2. Connect Plane, and turn on tasks for the room.

- Screen: Settings, "Tasks and Plane", "Connect Plane". It leads you through the steps.

```
murmur plane connect
murmur plane look
murmur room tasks on
```

`look` shows what the key opens now. `murmur plane disconnect` ends the connection. Your tasks stay
in Plane.

You type the key on one machine, and all your machines get it.

### See which agent did what

I want to know what each agent did to my tasks, and when.

- Screen: "Tasks", then "Who did what". Choose an agent under "By".

```
murmur history --tasks
murmur history --tasks api@desk
```

In Plane, each task has one comment with the same steps.

### Use another Plane in another room

I have Plane at work and one at home, so that each room takes its tasks from the correct one.

- Screen: Settings, "Tasks and Plane", "Plane", "Connect another account". Then press "Use in this
  room" at the account that you want.

```
murmur plane connect https://tasks.example.com/home --name home
murmur plane use home
murmur plane projects GARDEN
```

`murmur plane accounts` shows all accounts and the rooms that use them.

### Give murmur a new key for Plane

I removed a machine, so that the old key must not work any more.

1. Make a new key in Plane, with the same account.
2. Give it to murmur once.
3. Delete the old key in Plane.

- Screen: "Your accounts", "New key".

```
murmur plane key shop
```

### Give an agent a project

I want each agent in one project, so that it does not touch the others.

- Screen: open the agent, "Its settings", and choose the project.

```
murmur room project api@desk SHOP
```

A room works on all projects that its agents have.

### Write a task

I want to describe a goal, so that the lead gives it to a worker.

- Screen: open Tasks and write a new one. "Who does it?" gives it to an agent at once.

```
murmur tasks new
murmur tasks new "Customers can pay by card" --to api@desk
murmur tasks
murmur tasks edit SHOP-12 "Customers can pay by card"
murmur tasks refresh
```

The task goes from To do to In work, then to Review and Done. `edit` writes it again, and `refresh`
looks in Plane at once.

### See how the work of a project goes

I want to see where each task is, so that I know what is stuck and what waits for me.

```
murmur tasks flow
murmur tasks flow SHOP
```

It shows the stages, whose turn it is, and what does not go on.

### Give the agents a bigger goal

I want to say what I need once, so that the agents plan it and do the parts in the right order.

- Tell the lead what you want. It answers with its plan, and the work begins.

```
murmur tasks new "Customers buy without calling us" --goal
murmur tasks new "Customers can pay by card" --part-of SHOP-10 --risk money
murmur tasks plan SHOP-12 --part-of SHOP-10 --after SHOP-11
murmur tasks show SHOP-10
```

You allow risky tasks first, such as those with money. At the end, you finish the goal.

### Let agents run the tests before they finish a task

I want to know that the checks of my project pass, so that nobody finishes work that is broken.

```
murmur room program SHOP "scripts/check.sh"
murmur tasks show SHOP-12
```

The agent runs the command itself. `show` says when it passed.

### Keep the machine fast while many agents work

I want agents to write first and test later, so that their tests do not slow down all the others.

- Screen: open "Tasks", choose the project, and open "Checks".

```
murmur room pace SHOP
murmur room pace SHOP test
murmur room pace SHOP --writers 5 --testers 2
```

murmur tells the agents what they may do now. It cannot stop a command.

### Let one task pass a check

I want one small task to go on without a review, and keep the review for all others.

- Screen: open the task, and choose "Pass once" in "Checks of this task".

```
murmur tasks check SHOP-12 review once
```

It asks for your PIN, because murmur then checks less.

### Say when a task is due

I want to say until when I need something, so that the agents see how much time is left.

- Screen: open the task, and choose "Goal, order, priority, time and risk" in its menu.

```
murmur tasks plan SHOP-12 --due 2027-01-05 --expect 2h
murmur tasks show SHOP-12
```

### Say what goes first

I want my agents to do the most important task first.

- Screen: open the task, and choose "Goal, order, priority, time and risk" in its menu.

```
murmur tasks plan SHOP-12 --priority urgent
```

You can also set the priority in Plane.

### See where the time goes

I want to see what costs the most time, so that I can change that first.

```
murmur tasks flow SHOP
```

"Where the time went" names the largest loss, and what helps.

### Allow a task that somebody else wrote

I want to read a task from others first, so that nobody else controls my agents.

- Screen: the Inbox shows the task.

```
murmur tasks show SHOP-14
murmur tasks allow SHOP-14
```

To let the lead begin such tasks without you, run `murmur room others begin`.

### Finish a task, or give it back

I want to check the result, so that only good work is done.

```
murmur room finisher me
murmur tasks finish SHOP-12
murmur tasks give-back SHOP-12 "The receipt is missing"
```

If the project has a reviewer, that agent looks first. `murmur tasks show SHOP-12` then shows what
it tried. With `murmur room finisher reviewer`, it also finishes the task for you.

### Change what happens to a task

I want to stop, move or cancel a task, so that agents work on the right thing.

- Screen: open the task. It shows what you can do now.

```
murmur tasks give SHOP-12 api@desk
murmur tasks take-back SHOP-12 "Something else is more urgent"
murmur tasks move SHOP-12 later "Not this month"
murmur tasks cancel SHOP-12 "Nobody needs it any more"
```

### Answer what an agent proposes

I want to see what agents propose, so that no good idea is lost.

- Screen: open Tasks. "Proposed by agents" is above the tasks.

```
murmur tasks proposals
murmur tasks answer 1a2b3c4d added
murmur tasks answer 1a2b3c4d joined SHOP-12
murmur tasks answer 1a2b3c4d refused --why "We have this already"
```

"Join" on the screen shows your open tasks. Choose the one that the proposal belongs to.

The lead answers each proposal by itself. You only do it if you want to.

### Write something about a task

I want to add a fact to a task, so that everybody who works on it knows it.

- Screen: open the task and choose "Write a comment".

```
murmur tasks comment SHOP-12 "The bank is closed on Friday"
```

### Help a task that does not go on

I want to clear up what stops a task, so that the work continues.

- Screen: the Inbox shows it under "Needs a look".

```
murmur tasks unclear SHOP-12 "What is a slot?"
murmur tasks wait SHOP-12 "The bank has to answer first"
murmur tasks to-review SHOP-12 "Customers can pay by card" --checked "I paid one order"
murmur tasks reviewer SHOP-12 web@laptop
murmur tasks put-away SHOP-12
```

- `unclear` says that you do not understand the task. The lead writes it again.
- `wait` says what the task waits for.
- `to-review` sends a finished task to review, in the place of its agent.
- `reviewer` chooses who checks it.
- `put-away` removes the note about a change that Plane refused.

## Clipboard

Details: `murmur docs clipboard`.

### Copy here, paste there

I want to copy on one machine and paste on another, so that I do not send files to myself.

1. Mark something, and press Ctrl+Alt+Super+C.
2. On the other machine, click where you want it, and press Ctrl+Alt+Super+V.

This is enough on X11, sway, macOS and Windows. On GNOME, KDE and COSMIC with Wayland, press Ctrl+C
before the first key, and Ctrl+V after the second one. If a step is left for you, the notification
begins with it. `murmur docs clipboard` has the exceptions.

Your machine can have other keys: run `murmur hotkeys`. If a key does nothing, run
`murmur hotkeys test` on both machines.

```
murmur hotkeys install
murmur hotkeys test
murmur copy
murmur paste
murmur paste --here
murmur paste --save
murmur config set paste-at-cursor off
murmur config set stream-keys off
```

`murmur paste --here` saves the files in the folder of the terminal. This works with text, pictures, files and folders. Agents cannot read it. `murmur hotkeys` shows
the keys, and `murmur hotkeys remove` removes them. To choose other keys, press "Change" beside
"Hotkeys" on the page of the machine.

### Share a text from a phone

I want to put a link or a code from my phone on my computer, so that I do not type it.

- Screen: open Clipboard and press "Share a text". Paste or write the text, then press "Share".
  murmur says which keys paste it on the computer.

### Collect files, and continue a paste

I want to collect files from several places, so that I paste them all at once.

```
murmur copy --add
murmur paste --continue
```

If the connection breaks, murmur keeps what arrived. It asks you if it continues when the other
machine is back.

### Find an older copy

I want to use an earlier clip again, so that I do not copy it again.

- Screen: open Clipboard.

```
murmur clip
murmur clip show 3f9c2a-4
murmur clip save 3f9c2a-5 --to ~/Downloads
```

### Share from a script

I want to share a text or a file without the clipboard, so that a script can do it.

```
murmur clip copy "https://example.com/design/login"
murmur clip copy --file report.pdf
```

## Window, page and phone

Details: `murmur docs screens`.

### Open murmur on the computer

I want one key for murmur, so that it is there when I need it.

- Press Ctrl+Alt+Super+M. Press it again to hide the window.

```
murmur ui
murmur ui --page
murmur ui --at middle
```

`--page` opens the page in your browser. `--at` chooses the place of the window: `middle` or `edge`.

### Work without the mouse

I want to use only the keyboard, so that I am faster.

- Screen: press F1 or `?` to see the keys. Ctrl+K finds a view, an agent or a group.

### Use murmur on the phone

I want to answer from my phone, so that agents do not wait while I am away.

1. Install Tailscale on the phone, and sign in with the same user.
2. Run the command, and scan the picture with the camera.
3. Type the password of murmur on the phone.

```
murmur web phone
```

If the page does not open, run `murmur web`. It says why. `murmur web disable` turns the page off on
all of your machines, and `murmur web enable` turns it on.

### Remove a phone

I want to block a lost phone, so that nobody uses murmur with it.

```
murmur web devices
murmur web end my-phone
```

`murmur web end --all` signs out all devices. If somebody knows your password, change it too.

### Answer a notice about a new device

A device signed in on the page, and I want to say if it was me.

- Screen: press the line "signed in on the page" in the Inbox. Choose "That was me" or "That was not
  me".

```
murmur web known my-phone
```

### Choose the notifications

I want to choose how murmur tells me something, so that it does not disturb me.

```
murmur config set notifications buttons
murmur config set notifications off
murmur config
```

`murmur config` shows all settings of this machine.

### Hear when an agent needs me

I want to hear that an agent waits, on the machine that I use, so that I need not look.

```
murmur sounds
murmur sounds test
murmur sounds set done done
```

One machine plays, never two. Your phone plays too, while you look at the page.

- Screen: Settings, "Notifications", "Sounds".

### Turn off one type of notification

I want no pop-up if a machine is hot, but I want all others, so that I see only what helps me.

```
murmur notifications
murmur notifications too_hot off
murmur sounds set too_hot off
```

The first command shows all types and their names.

- Screen: Settings, "Notifications", "What murmur tells you". "All off" turns off a whole group.

### See how far my files are

I want to see how long a large copy needs, while I work in another program.

```
murmur notifications progress on
```

A card at the edge of the screen shows each file, the speed and the time that is left. Press "Stop" on
it to end the transfer. If something stops by itself, the card says why.

- Screen: Settings, "Notifications", "Progress of files". The screen "Transfers" has the same files.

### Put the notifications where they do not disturb me

I want murmur's own boxes at the top left, because my work is at the right.

```
murmur notifications style murmur
murmur notifications place boxes top-left
murmur notifications test
```

- Screen: Settings, "Notifications", "Look of the boxes" and "Place on the screen".

### Find a setting

I want to change something, but I do not know where it is.

- Screen: Settings, "Find a setting". Type a word, then press the line that you want.

### Have no sounds for some time

I want silence in a meeting and at night, so that nothing disturbs me.

```
murmur sounds pause 1h
murmur sounds quiet 22:00-07:00
murmur sounds volume 0 --on desk
```

- Screen: the palette, "Pause sounds".

### See several agents side by side

I want to see many agents at once, so that I can compare what they do.

- Screen: Settings, layout `herdr`.

## Several rooms

Details: `murmur docs rooms`.

### Make one more room

I want a second room, so that the work for a client stays apart.

- Screen: "Rooms", "New room".

```
murmur room new client-work
murmur room list
murmur status --room client-work
```

### Use the same PIN for new rooms

I want to type it once, so that a new room is quick to make.

- Screen: Settings, "Defaults for new rooms".

```
murmur defaults pin
murmur room new studio --default-pin
```

### Move an agent to another room

I want an agent in another room, so that it helps there.

- In Rooms: drag the agent on the map to the room. On a phone, hold it for a moment first. Or press
  `m`. Read what changes, and press "Move". `m` shows all your rooms, also those that this machine
  does not serve yet.
- In Claude Code: type `/murmur move client-work`.
- From any machine: run `murmur agents move api@desk client-work`.

An agent is in one room at a time. In a room with a PIN, a move from Claude Code waits for your yes.
If the machine is off, the move waits until it is back, for up to 7 days.

### Rename or leave a room

I want to change or leave a room, so that my list stays correct.

```
murmur room rename client-work studio
murmur leave --room studio
```

**Warning:** `leave` deletes the data of the room from this machine.

## Other people

Details: `murmur docs rooms`.

### Invite a colleague

I want to share one room, so that our agents work together.

1. Run `invite`, and send the code privately.
2. Your colleague runs `accept`, and types the code.
3. Your colleague types `/murmur in client-work` in each Claude session that takes part.

```
murmur invite ann --as bob --room client-work
murmur accept
```

Each person decides about messages to their own agents. To choose what the others call you, run
`murmur humans name bob`.

### Write to a colleague

I want to ask a person something myself, so that no agent is between us.

```
murmur person write ann "Can we ship today?"
murmur person read ann
```

In the window and on the page, open Chats and choose the person under "People". No agent sees this
chat. If Ann is offline, your message arrives later by itself.

### Ask a colleague for an agent

I need an agent that knows the project of a colleague. I say what it is for, and they decide.

```
murmur person ask-agent ann --why "Check my plan for the shop"
murmur person requests
```

Ann sees the request in the Inbox and lends one agent:

```
murmur person lend 3f9a2c-5 api --level full --for 2h
```

Then I work with it. Both of us can end it:

```
murmur person agent 3f9a2c-5 "Please look at plan.md"
murmur person end 3f9a2c-5
```

### Join the room of a colleague on my net

My colleague shows their room on our net. I find it and ask to join:

```
murmur around
murmur around ask-join garden --why "I do the tests" --as ann
```

They read my reason in the Inbox and say yes. Then I enter the room, without a code:

```
murmur around requests
murmur around enter 3f9a2c
```

### Let people on my net ask me

I choose what others see. Each request comes to my Inbox, and I decide:

```
murmur around find-me on --as ann
murmur around show-room on --room client-work
murmur around accept 3f9a2c
murmur around refuse 7b21d0 --block
```

### Remove a person

I want to end the work with somebody, so that they get nothing new.

```
murmur humans --room client-work
murmur humans remove ann --room client-work
```

If nobody used the code yet, `murmur invite ann --cancel` makes it useless.

## Networks

Details: `murmur docs nets`.

### Use a second network

I want a room on another Tailscale or Headscale network, so that I can work there.

**Warning:** a switch stops all that uses the current network, such as SSH.

1. On each machine, log in to the second network with `tailscale login`.
2. Look at your nets with `murmur net`. Add the new one once. It counts for all your rooms and
   machines.
3. Move the room. First you see what happens to each machine. Then you say yes.

```
murmur net
murmur net add work --found work.example
murmur net move work
```

If a machine cannot come, murmur says why, and you decide. `--stay laptop` leaves a machine where it
is.

### Undo a move to another network

I moved a room, and I want it back.

```
murmur net back
```

The room goes back with the machines that moved. This works once, on the machine where you started
the move.

### Change the list of networks

`murmur net ignore` hides a new network that you do not want. `murmur net use work` switches only
this machine. `murmur net allow` lets a machine work on a network, and `murmur net deny` takes it
off. `murmur net rename` gives it another name, and
`murmur net remove` takes it out of the list.

## The page on all your machines

Details: `murmur docs web`.

### Move the page to another machine

I want to switch a machine off, so that my phone still works.

You do not have to do anything. If the machine that serves the page is off, another one serves it
after approximately 10 seconds. To choose the machine yourself:

```
murmur web move laptop
murmur web move --auto
```

The second command lets murmur pick the machine again.

### Keep the page away from a machine

I want that one machine never serves the page.

- Screen: in Settings, "Web page", turn off the switch of the machine.

```
murmur web never laptop
murmur web never laptop --off
```

## Other machines

Details: `murmur docs ssh`.

### Open a terminal on another machine

I want to work on my laptop from my desk, so that I do not have to walk to it.

```
murmur ssh laptop --allow
murmur ssh laptop
murmur ssh laptop -- uptime
```

The first command is necessary only once for each machine. It asks for the PIN and for your murmur
password. If your own SSH setup works, you do not
need it.

### Change a machine without going to it

I want to change and repair my computer at home from my laptop, so that I do not have to be there.

```
murmur machines allow on --on desk
murmur config --on desk
murmur config set notifications off --on desk
murmur hotkeys install --on desk
murmur doctor --on desk
```

The first command is necessary only once for each machine. It asks for the PIN and for your murmur
password. It also lets you start agents and open a terminal there. If the machine is off, small changes wait: `murmur machines waiting`. Details:
`murmur docs afar`.

### Let my machines work on each other

I want one yes for all of my machines, so that I can work from any of them.

```
murmur machines allow on --on-all
murmur machines allow
```

You type the PIN and the password once. The second command shows what is open on each machine. To close
them all, run `murmur machines allow off --on-all`.

### Let an agent run one command on another machine

I want an agent to look at a full disk on my server, but only with my yes.

1. The agent asks for one command and gives a reason.
2. You see the full command, the machine and the user, on any machine or phone.
3. Allow it with your PIN, or refuse it.

```
murmur requests
murmur requests accept 3f9c2a-7
```

The command runs once. The agent gets the result.

## Security

Details: `murmur docs security`.

### Protect my decisions

I want a PIN, so that no program can approve something in my name.

- Screen: "Rooms", open the room, "Set a PIN".

```
murmur pin set
murmur pin change
murmur pin reset
murmur pin remove
```

`reset` is for a PIN that you forgot.

The password is for you and all rooms. The PIN protects one room.

### Remove a lost machine

I want to lock out a stolen laptop, so that it gets nothing new.

- Screen: open the machine, "This machine is lost".

```
murmur machines lost laptop
```

murmur shows what only that machine has. Then it asks for your password, and for a new one. Details:
`murmur docs backup`.

### Log in

I want to type my password once, so that murmur knows me in this terminal.

```
murmur login
murmur logout
```

The first command that needs you asks as well. A Claude in the same terminal is not logged in.
Details: `murmur docs login`.

### Change my password, or replace a forgotten one

I want another password, so that nobody who knows the old one gets in.

- Screen: "Settings", "Password and machines".

```
murmur password
murmur password forgot
murmur password stop
```

`forgot` needs no old password. The new one counts after 24 hours, and `stop` ends that on any machine.

## Updates and storage

Details: `murmur docs upkeep`.

### Update all machines

I want one command for all machines, so that they keep working together.

- Screen: the Inbox shows a new version. Press install.

```
murmur update --everywhere
murmur update --rollback
murmur version
```

`--rollback` goes back to the version before.

Machines with different versions do not work together. Messages wait until the update.

### Decide later about a new version

I want to skip a version, so that murmur does not ask me again.

- Screen: press "Later" or "Skip this version".

```
murmur update --later
murmur update --skip
murmur config set update-check off
```

### Choose how much murmur keeps

I want to limit the storage, so that my disk does not fill up.

```
murmur storage
murmur storage keep --files 50GB --largest 200MB
```

### Save everything in a backup

I want a copy of my rooms and settings, so that a broken disk takes nothing from me.

- Screen: "Settings", "This machine", "Backup".

```
murmur backup
murmur backup auto on --folder /media/disk --copies on
murmur backup list
```

Each backup is encrypted with a password of its own. With `auto on`, murmur makes one each day. Details:
`murmur docs backup`.

### Bring everything back on a new computer

My computer broke, and I want my rooms on the new one.

1. Install murmur, and copy the backup to the new computer.
2. Run the command, read what it shows, and say yes.

```
murmur restore desk.murmur-backup
```

If another machine of mine runs, the rooms come from there, with everything newer.

## Repair and removal

Details: `murmur docs trouble`.

### Repair murmur

I want murmur to find the problem, so that I do not need to know how it works.

```
murmur fix
murmur doctor
murmur explain tailnet.shields_up
```

- Screen: press "More about this" below an error.

`fix` asks before each change. `doctor` only looks. `explain` says more about an error code.

### Stop or start the background service

I want to stop murmur for a while, so that this machine does nothing.

```
murmur service status
murmur service stop
murmur service start
murmur service restart
```

murmur starts at login. `murmur service disable` changes that, and `murmur service enable` turns it on
again.

- Screen: open "Machines", then the machine, then "Start murmur at login". Stop and start stay in the
  terminal.

### Name a machine

I want a clear name for a machine, so that addresses are easy to read.

- Screen: open "Machines", press the three dots at the machine, then "Rename".

```
murmur machines
murmur machines rename laptop travel
```

### Use murmur in a script

I want a script to write to an agent, so that it hears of a problem at once.

```
make test || murmur send api@desk "The tests fail" --file test.log
murmur status --json
```

With `--json`, a command never asks questions. The exit code tells the result: see
`murmur docs messages`.

### Remove murmur

I want to take murmur off a machine, so that nothing of it stays.

```
murmur uninstall
```

It asks if it deletes your data too.

## Two names for the same list

Some commands show a list when you type them alone. The long form does the same:

- `murmur agents list`, `murmur machines list`, `murmur humans list`, `murmur room show`
- `murmur approvals list`, `murmur questions list`, `murmur requests list`
- `murmur policy list`, `murmur defaults show`, `murmur net list`
- `murmur clip list`, `murmur files list`, `murmur tasks list`
- `murmur plane status`, `murmur plane accounts`, `murmur web status`, `murmur service status`, `murmur storage show`

For all options of a command, add `--help`. `murmur docs` lists all pages of this guide.
