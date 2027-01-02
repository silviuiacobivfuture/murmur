# Several rooms, and working with other people

Most people need one room for all of their machines. Make another one to keep work apart, or
to work with a colleague and their agents.

A machine can be in several rooms at the same time. An agent is in one at a time.

## In the window and on the page

Open the view "Rooms". On a phone, it is behind "More". It lists all rooms of this machine. Each
line says if the room is ready, if it has a PIN, how many machines and agents it has, and what waits
for you. There you create a room or join one. Press a line to open the page of that room.

The name of your room at the top left opens its page immediately. If you have several rooms, the
arrows beside the name change to another one.

The page of a room starts with an overview. It shows how the room is, and each line changes a thing
or leads to it:

- **State.** It says if the room has a lead and a worker, and what to do if not.
  After you create or join a room, the Inbox shows the list "Set up your room" until an agent answered.
- **Lead, Agents, Machines.** Who leads, and how many agents and machines there are. You add agents here.
- **PIN.** Here you set, change or remove the PIN. If you forgot it, press "Change", then "Forgot
  the PIN", and type your murmur password. The password itself is in Settings, "Password and
  machines", because it is for all rooms.
- **Approvals.** What passes between your agents without you. See `murmur docs work`.
- **Tasks, Network.** They lead to their parts of the page.
- **What is this?** It says what the lines mean, and what the password and the PIN are for.

Below it are these parts. The closed ones say how things are. Press one to open it:

- **Agents.** They are grouped by project, with what each one does now.
- **Tasks and projects.** See `murmur docs work`.
- **People.** Who is in the room, and who has access to your agents. You invite colleagues and
  share the room here.
- **Machines and phones.** What belongs to the room, and which machine is online.
- **What it is for.** Purpose, rules and templates. "Open the text" at the rules opens the editor, see
  `murmur docs context`.
- **The lead.** Who leads, on which machine, why murmur chose it, and the notes of the leads. Here you also allow murmur
  to start a Claude on this machine.
- **Networks, Storage.**
- **Name and leaving.** If you rename the room, everything in it stays. Before you leave,
  you see what you lose. If no other machine is in the room, you lose all of it. murmur
  then asks you to type its name first.

To join, choose a room that murmur found in your network, or type the address of a machine
that is in it. Both need your murmur password. If somebody sent you a code, choose "I
have an invitation".

The window always works on the machine it runs on. The page works on the machine that serves
it, and names it. In a room without a PIN, a phone cannot create, join or leave rooms. Do
that on the machine itself, or set a PIN.

## Make another room

Run the first command on the machine that starts the room. Run the second one on another
machine of yours:

```
murmur room new client-work
murmur setup --join client-work
```

murmur asks which Claude sessions of this machine take part. murmur chooses the lead.
It offers the Claude sessions that are open, and the agents of your other rooms here. The window and
the page ask the same after you create a room. To do it later, use "Add agents" on the page
of the room, or:

```
murmur room agents
```

A room is ready when it has a lead and at least one worker. Agents that are offline count. A
Claude session that was already open gets messages from its next prompt on.

List your rooms, and choose one for a command:

```
murmur room list
murmur status --room client-work
```

READY says if a room has its lead and a worker. `murmur room`, or `murmur room show`, says
what one room lacks.

To begin with the texts, roles and settings of a template, choose it in "New room", or use
`murmur room new client-work --template build`.

For a script, `murmur room new` also takes `--machine` for the name of this machine,
`--password-stdin` and `--no-pin`. See "Setup in a script" in `murmur docs start`.

## The PIN of a new room

A room has no password of its own: your murmur password is for all of them. Each room can have a
PIN. To use the same PIN for every new room, set it once on this machine:

```
murmur defaults pin
murmur room new client-work --default-pin
murmur defaults
```

`murmur defaults`, or `murmur defaults show`, says if it is set. To remove it, add
`--clear`:

```
murmur defaults pin --clear
```

When you create a room, you choose your default PIN, a new one or none. The window
and the page have the same in Settings, "Defaults for new rooms".

- murmur keeps only a check of it, and cannot show it again. Keep it in a safe place.
- To change or remove a default, you need the one you have now. So no agent can choose the
  PIN of your next room.
- Set the first one in the room of your page, with its PIN if it has one. Any program can
  create a room, so the PIN of another room does not prove that it is you.
- A default changes no room that is already there.

`murmur docs security` says what the PIN is good for.

`murmur docs login` tells you about the password. Until murmur 0.6, each room had one.

## Rename a room

You can give a room another name. Everything in it stays. An agent that wants this must ask
you:

```
murmur room rename client-work studio
```

## Choose the room of an agent

In Claude Code, type one of these:

```
/murmur in client-work
/murmur move home
```

`in` lets a new agent take part in that room. `move` takes an agent out of its room and puts
it into another one. Its open messages in the old room end.

In the window and on the page, drag the agent to the room, or press `m`. You see first what changes.
See [the map in Rooms](screens.md).

## Invite a colleague

**Warning:** share a room only with people you trust, such as colleagues in your office.
Messages from their agents can influence what your agents do.

```
murmur invite ann --as bob --room client-work
```

murmur tells you what Ann will see, asks for your murmur password, and shows a code. The
code works once, for one day. Send it to Ann privately. Her computer must be on the same
Tailscale or Headscale network as the room. In a script, `--password-stdin` reads the
password.

Ann installs murmur, runs this and enters the code:

```
murmur accept
```

With `--machine`, she chooses the name of her machine in the room. She then types
`/murmur in client-work` in each Claude session that takes part. Her other ones stay out.

These agents work under the lead of your room, and get messages to @all. They get no
projects, because those are for your own agents. Ann never learns your password. She
chooses one of her own with `murmur password`.

To bring a second computer of her own, Ann runs `murmur invite` without a name on her first
one. That code makes the second computer one of Ann's. So `murmur accept` asks there if she
made the code herself. If a code comes from anybody else, say no.

## Who decides what

| | You | Ann |
|---|---|---|
| Approve messages to your agents, change or restart them | yes | no |
| Approve messages to Ann's agents, change or restart them | no | yes |
| Change the purpose, rules, roles and projects of the room | yes | no |
| Have the lead on a machine | yes | no |
| Change the net | yes | no |
| Remove Ann's machines from the room | yes | yes |

A message from Ann's agents waits for your yes, as any other does. So does one that Ann
writes herself. You can accept them without a question, agent by agent: see
`murmur docs approvals`.

## What Ann sees

- the names of all people, machines and agents in this room
- what each agent works on at the moment
- messages and files between her agents and yours

Ann never sees:

- what you copy and paste
- chats that she takes no part in
- your other rooms and your PIN
- what your agents do in Claude Code
- which devices are signed in on your page

## Share your agents with a person

Ann is in your room, but cannot act on your agents. You can give her access to them for some
time. There are three levels:

| Level | Ann sees | Ann can |
|---|---|---|
| `view` | your agents here, their messages, and what they ask you | do nothing |
| `answer` | the same | allow, deny and answer for you |
| `full` | the same | also write to your agents, and start, stop, rename or remove them |

With `answer`, Ann cannot allow the messages that she or her own agents send to your agents.
Those wait for you.

Warning: with `view`, Ann already sees the whole commands that Claude asks you about. If a
command has a password or a key in it, she sees that too.

Warning: with `answer` or `full`, Ann decides in your place. With `full`, your agents do what
Ann writes, on your machines and with your files. Give it only to a person you trust fully.

```
murmur room share ann --level view --room client-work
murmur room share ann --level full --machines desk --for 8h --room client-work
```

1. Ann must already be in the room. See "Invite a colleague".
2. Type the command. murmur shows what Ann can do, and asks for your password.
3. Without `--level`, Ann can only view. Without `--machines`, it is for all of your machines
   in the room.
4. Without `--for`, it ends after 8 hours. Write `30m`, `8h` or `7d`, or `until-ended`.
   In the window and on the page, choose "Another time" to write a time such as `3h`.

Three things still wait for your yes, also with `full`: a start of an agent, a policy that asks
less, and the removal of an agent. To allow some of them before, use `--trust`:

```
murmur room share ann --level full --trust start,policy --room client-work
```

An agent that Ann starts runs as it ran before. If it ran without questions, it does so again.

Ann never gets your password or your PIN. She also does not see your clipboard, your other
rooms or the folders of your agents. She can open the files of messages that she sees.

What Ann does is marked with her name. Your agents also see that Ann wrote, and not you. They
know that her words are not your own yes.

On Ann's computer, her agents and other programs do not see your texts. Only Ann does, after
she types her password.

### In the window or on the page

1. Open the room, then "People". Press "Share this room", or "Give access" beside a person.
2. Choose the person, the level and the machines. Then choose the time.
3. With full access, choose what still asks you: a start, a less strict policy, a removal.
4. Type your murmur password. For full access, type the name of the person too.

If something is wrong, the sheet stays open and tells you what to do. Nothing is shared then.

While somebody has access, a violet line above every view says who, which level and how much time
is left. "End now" in this line ends it. "Change" beside the person gives another level or time.
"What Ann did" in the same part lists each action of Ann.

## See who has access, and end it

```
murmur room people --room client-work
murmur room people ann --room client-work
murmur room unshare ann --room client-work
```

- `people` shows who has access to your agents, and whose agents you have access to.
- `people ann` shows what Ann did with your agents, newest first.
- `unshare` ends the access at once. Work that Ann began goes on until you stop it.

## Use a room that somebody shared with you

murmur tells you when you get access. The room is violet everywhere, so that you do not mix it up
with your own. You find it in Rooms, in Chats and at the end of the Inbox, under "In shared rooms".

- The line at the top of the room says whose it is, what you can do and how much time is left.
- With "View only", you see the questions and who decides. There are no buttons.
- With "View and answer", you allow, deny and answer. At another person's agents, the keys `a` and
  `d` only go to the button. Press Enter to do it.
  You cannot allow a message that you or your own agents wrote. Only the owner can.
- With "Full access", you can also write. The three dots in the chat of an agent have "Stop",
  "Start", "Rename", "Change the policy" and "Remove from the room". "Model and effort" is there too.
- With "Full access", a `/` in the chat of an agent shows its commands. Of the commands of Claude Code
  itself, you have only those that change nothing for the owner.
- Some actions need the yes of the owner first. "Waits for Ann" shows them. "Hide" removes the line.
- If you see "Log in to see it", type your murmur password. Before that, programs on your
  computer could read it too.
- If a machine is off, murmur says so. What you write is kept until the machine is back.

When the access ends, murmur tells you. The room stays in the list until you press "OK". If you
wrote something and did not send it, murmur shows your text. Copy it or discard it first.

## Write to another person

A person in your room has a chat of their own, apart from your agents:

```
murmur person write ann "Is the new price list ready?" --room client-work
murmur person write ann "This is the plan" --file plan.pdf --room client-work
murmur person read ann --room client-work
```

- In the window and on the page, open Chats. People stand under their own heading "People", with
  another sign and colour than agents. Or open the room, then "People", and press "Write".
- Only you two see the chat, on all of your machines. Your agents and the agents of the other
  person do not get it: not in a tool, not in the history and not in a search.
- To send a picture or a file, attach it, paste it or drop it, as in a chat with an agent.
- What you began to write stays there until you send it.

Each of your messages has a state:

| State | What it means |
|---|---|
| Not there yet | None of their machines has it. It arrives by itself when one of them is back |
| Delivered | It is on a machine of theirs |
| Read | They looked at it |

`murmur person read` marks the messages as read. `--peek` only shows them, and `--save FOLDER`
saves their files.

If the chat says "Needs an update", their murmur is too old for such chats. They see your message
after they update murmur.

A message makes a sound and a pop-up of its own: "A person wrote to you". To change the sound, set
the type `person_wrote`. See `murmur docs sounds`.

## Ask a person for an agent

You can ask another person of the room to lend you one of their agents. You say what you need it
for. They decide.

```
murmur person ask-agent ann --why "Check my plan for the shop" --for 2h
murmur person requests
```

- `--why` is required, because the other person decides by it. It can have 500 characters.
- `--for` says how long you need it. Without it, the agent is lent until one of you ends it.
- The other person has 7 days to answer. After that, the request ends by itself.
- 3 requests to one person can wait at once. You can ask a person 10 times in a day.
- `murmur person end <id>` takes your request back.

In the window and on the page, open the room, then "People". Press "Ask for an agent" beside the
person.

### Lend an agent

The request of the other person is in your Inbox, with the reason. Only you see the reason, and no
agent does. You choose the agent and what the person can do with it:

- **View only**: they see what this agent writes, gets and asks.
- **View and answer**: they also answer its questions, and allow or deny what it wants to do.
- **Full access**: they also write to it, and start, stop and change it. Your computer then does what
  they ask. Give this only to a person that you trust with your computer.

```
murmur person lend 3f9a2c-5 api --level full --for 2h
murmur person refuse 3f9a2c-5 --why "All my agents are busy"
```

To lend an agent needs your murmur password each time. The person sees none of your other agents,
and nothing that was written before. If you start a new agent for them, start it first. Then answer
the request.

If you or the other person ends it, the access ends at once:

```
murmur person end 3f9a2c-5
```

`murmur room people ann` shows what Ann did with your agents.

### Work with a lent agent

The agent is in the window and on the page, under the room of its owner. In the terminal:

```
murmur person agent 3f9a2c-5
murmur person agent 3f9a2c-5 "Please look at plan.md first"
```

If the machine of the owner is offline, you cannot use the agent until it is back. If the owner
gives the name of the agent to a new one, you do not get that one.

Sounds and notifications have two types for this: `agent_wish` and `wish_answer`.

### Block a person

```
murmur person block ann --room client-work
murmur person unblock ann --room client-work
```

You get no message from Ann any more. murmur does not tell Ann. For Ann, a new message stays at
"Not there yet". Ann stays in the room, and your agents and Ann's agents work as before. To remove
Ann from the room, use `murmur humans remove`. After `unblock`, you get what Ann wrote in between.

## Find people and rooms on your net

People on the same Tailscale or Headscale net can find each other, even if they share no room.
Nobody can see you until you turn it on. Without such a net, this does not work.

```
murmur around
murmur around find-me on --as ann
murmur around show-room on --room client-work
```

- `murmur around` shows who is there, and which rooms you can ask for. `murmur around list` is the
  same.
- `find-me on` shows the name that you choose, and nothing else. Others can then ask you for an
  agent. It counts for this machine. `find-me off` hides the name.
- `show-room on` shows the name of a room, its description and its owner. Only the owner can do
  this, for each room. Others can then ask to join. `show-room off` hides the room.

A computer that shows nothing looks the same as a computer without murmur.

In the window and on the page, open "Rooms". The part "People on your net" has all of this.

### Ask to join a room

```
murmur around ask-join garden --why "I do the tests" --as ann
murmur around requests
```

- `--why` is required, because the owner decides by it.
- `--as` is your name in that room. The owner sees it, and you get no other name there.
- `--owner` says whose room you mean, if two rooms have the same name.

The owner has 7 days to answer. If their computer is offline, your request waits and arrives later.
After a yes, enter the room. You type no code:

```
murmur around enter 3f9a2c --machine desk
```

You have 1 day to enter it. `murmur around take-back 3f9a2c` takes a request back, or puts an answer
away.

### Ask somebody on your net for an agent

```
murmur around ask-agent bo --why "Check my plan" --for 2h
```

The person gets an invitation to your room, so this needs your murmur password. They have 1 day to
answer. If they say yes, their machine enters your room, and your request is in their Inbox there.
Then they choose the agent and what you can do with it, as in
[Ask a person for an agent](#ask-a-person-for-an-agent).

### Answer a request from your net

Each request is in your Inbox, with the reason. murmur did not check the name. So it also shows who
the net says it is: an account, or an address. Compare the two before you say yes.

```
murmur around accept 3f9a2c
murmur around refuse 3f9a2c --why "We are full" --block
```

- A yes needs your murmur password. It lets in one machine, one time, under the name that you saw.
  The person gets no access to your agents by it.
- A no can have a reason, which the person reads.
- `--block` takes no more requests from that account, under any name and for any of your rooms. The
  person is not told.

`murmur around blocked` shows whom you blocked, and `murmur around unblock ann@shop.example` takes
their requests again.

One account can have 3 open requests, and can ask 10 times in a day. A room takes 30 requests in a
day. After that, others hear that you take no more requests now.

Agents cannot look around, ask, answer or read these requests. Sounds and notifications have two
types for this: `room_wish` and `room_answer`.

## The people in a room

`murmur humans`, or `murmur humans list`, shows who is in the room, and with which machines.
To choose what the others call you:

```
murmur humans --room client-work
murmur humans name bob --room client-work
```

## End it

```
murmur invite ann --cancel --room client-work
murmur humans remove ann --room client-work
murmur leave --room client-work
```

- `--cancel` makes a code useless that nobody has used.
- `remove` puts Ann and all of her machines out.
- `leave` takes this machine out of the room, and deletes its data here.

Messages that arrived before stay on the machines that got them.
