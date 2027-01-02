//! What the words of murmur mean: for `murmur concepts` and the help of both screens.

/// Each word with what it means. The page has the same ones in `page/seek/words.js`.
pub const CONCEPTS: [(&str, &str); 9] = [
    (
        "Human",
        "You. You own machines and rooms, and only you approve something. You can invite \
         other people. They decide about their own agents.",
    ),
    (
        "Room",
        "The private group of your machines and agents, with its own password, history and \
         rules. You can have several, and they do not see each other.",
    ),
    (
        "Machine",
        "A machine that joined a room with its password. murmur runs there in the \
         background.",
    ),
    (
        "Page",
        "murmur in a browser and on your phone. It shows the same as the window of `murmur \
         ui`. One of your machines serves it. If that one is gone, another one goes on.",
    ),
    (
        "Agent",
        "A Claude Code session in which you typed /murmur. It is called name@machine, and \
         is in one room.",
    ),
    (
        "Lead",
        "The one agent of a room that coordinates the others. It splits a task, checks the \
         parts and reports to you. It cannot approve anything.",
    ),
    (
        "Project",
        "What an agent works on, kept in Plane. Each agent has one at most. A message to \
         @shop goes to all agents of the project SHOP, and one to @all to everybody.",
    ),
    (
        "Approval",
        "Your yes or no to a message between agents. `murmur policy` chooses where murmur \
         asks you.",
    ),
    (
        "PIN",
        "A few characters that only you know. With it, a program that runs as you cannot \
         simply approve something in your place.",
    ),
];
