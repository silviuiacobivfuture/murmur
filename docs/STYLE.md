# How murmur writes

All texts of murmur follow the principles of ASD-STE100, Simplified Technical English. The
aerospace industry uses that standard, so that a reader understands a text the first time.
This applies to the guide, the README, screens, errors and release notes.

murmur follows the writing rules. It is not certified, and nobody checked its words against
the STE dictionary.

## Rules

1. **Keep sentences short.** Use at most 20 words in a step, and 25 in a description.
2. **Give one instruction in each sentence.** Start it with the verb: "Type the password."
3. **Put the condition first.** Write "If the phone is off, switch it on."
4. **Use the active voice.** Say who does it: "murmur asks you", not "you are asked".
5. **Use simple tenses.** Use the present where you can: "The agent reads the message."
6. **Use one word for one meaning,** and one meaning for one word. See the list below.
7. **Keep paragraphs short.** Use at most 6 sentences about one topic.
8. **Use no idioms and no jokes.** They are hard to translate.
9. **Put a warning before the step** that it is about. Say what can happen.
10. **Say what happens after a step,** so that the reader knows if it worked.
11. **Use a list** for three or more things, and a table to compare.

Code, commands and quoted screen texts stay as they are. A command in backticks counts as one
word.

## Words

| Word | Meaning |
|---|---|
| Human | the person who owns a room and decides in it |
| machine | a computer with murmur on it |
| room | a private group of machines and agents that work together |
| agent | one Claude Code session that takes part in a room |
| subagent | a helper that an agent starts for one part of its work |
| lead | the one agent of a room that plans and gives out the work |
| worker | an agent that does tasks |
| reviewer | an agent that checks the tasks of others |
| project | a project in Plane. An agent works in one at a time |
| task | one piece of work in a project, with a goal |
| the machine that serves the page | the machine on which the page is now |
| window | murmur's own program window on a computer |
| page | the same in a browser or on a phone |
| to open a machine | to get a terminal on another machine by SSH |
| password | the one password of the Human, for all machines and rooms |
| to log in | to show with the password, once in each terminal, that the Human is there |
| PIN | proves that the Human decides, and not a program |
| context text | what you write for agents about how they work: global, for a room, or for one agent |
| policy | what happens when a message arrives for an agent |
| scan | the look at what fills a disk |
| warning | the notice that a machine is not well |

Do not use other words for these. "Session" is only a session of Claude Code.

## Checks

- Tests count the words in the sentences of the guide, `murmur explain`, the window and the
  page. The limit is 25, and 20 in the steps of `murmur explain`.
- A test looks for each command of the program in the guide. A new command needs a place
  there before it is released.
- A new feature needs a story in [What you can do with murmur](guide/flows.md).
