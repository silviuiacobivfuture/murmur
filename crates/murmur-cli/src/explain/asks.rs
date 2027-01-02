//! Changes that need the Human, tasks, templates and versions.

use super::{Explanation, entry};

pub(super) const ENTRIES: &[Explanation] = &[
    entry(
        "request.altered",
        "You answered a request on one machine. Another machine of yours has a different request with the same number, so your answer did nothing there. A correct murmur never signs two requests with one number. So somebody may have the machine that asked. murmur tells you for 7 days.",
        &[
            "On the machine that has the different request, run `murmur requests`. Read it again, and refuse it.",
            "If you do not know why this happened, remove the machine that asked with `murmur machines remove`.",
        ],
    ),
    entry(
        "change.answered",
        "Somebody answered this request before, perhaps on another machine. The first answer counts.",
        &["`murmur requests` shows what waits for you."],
    ),
    entry(
        "change.by_hand",
        "Agents and programs can ask for this, and only you can allow it.",
        &[
            "Answer in the window, on the page or on your phone.",
            "Or run `murmur requests` in a terminal, not inside Claude Code.",
        ],
    ),
    entry(
        "change.needs_pin",
        "The change would let more pass without you. Without a PIN, any program on your machine could say yes to it.",
        &[
            "Set a PIN with `murmur pin set`.",
            "Then answer the request.",
        ],
    ),
    entry(
        "change.nothing",
        "The setting is like that already.",
        &["There is nothing to do."],
    ),
    entry(
        "change.outdated",
        "Agents or settings changed after you looked at the request, so a yes would do something else than you saw. Nothing was changed.",
        &[
            "Look at the request again. It shows the new outcome.",
            "Then answer it.",
        ],
    ),
    entry(
        "change.refused",
        "The Human said no to the same request less than a day ago.",
        &[
            "An agent should not ask again.",
            "If you changed your mind, change the setting yourself.",
        ],
    ),
    entry(
        "change.too_many",
        "Too many requests wait already: 3 of one agent, or 20 in the room. This keeps anybody from pressing yes without reading.",
        &["Answer the ones that wait. `murmur requests` shows what waits for you."],
    ),
    entry(
        "change.unknown",
        "There is no request with this ID in this room. It may have been withdrawn, or belong to another room.",
        &["`murmur requests` shows what waits for you."],
    ),
    entry(
        "change.unreadable",
        "A newer version of murmur made this request, and this machine cannot show all that it does.",
        &[
            "Update this machine with `murmur update`.",
            "Or answer on a machine that is newer. A no is possible here too.",
        ],
    ),
    entry(
        "request.not_built",
        "This version of murmur knows the request, but cannot carry it out yet.",
        &[
            "Run `murmur update`.",
            "If you have the newest version, it is planned for a later one.",
        ],
    ),
    entry(
        "room.not_owner",
        "The room belongs to another Human, who alone can change this.",
        &["Ask them to do it."],
    ),
    entry(
        "room.only_here",
        "The page belongs to a room without a PIN. Anybody who can open it could then create, leave or rename rooms, so that is only possible on the machine itself.",
        &[
            "Do it on the machine that the message names.",
            "Or set a PIN for the room with `murmur pin set`.",
        ],
    ),
    entry(
        "task.alike",
        "Open tasks say nearly the same.",
        &[
            "Look at those that the message lists. Use one of them.",
            "If this one is really different, repeat it with `sure`.",
        ],
    ),
    entry(
        "task.busy",
        "The agent works on another task. It has one at a time.",
        &["Wait until it has finished that one, or give this one to another agent."],
    ),
    entry(
        "task.changed",
        "Somebody changed the task in the meantime, for example in Plane. Nothing was written.",
        &["Read the task again. Then decide."],
    ),
    entry(
        "task.form",
        "The title or the text does not fit. A task says what somebody can do afterwards, why, and how anybody can tell that it is done.",
        &[
            "Correct what the message names.",
            "If it is right as it is, for example the name of a product, repeat it with `sure`.",
        ],
    ),
    entry(
        "task.not_allowed",
        "A task goes from one state to the next in a fixed way, and each step belongs to somebody: the lead gives work out, its worker finishes it, a reviewer accepts it.",
        &[
            "The message says who can do it. Leave it to them, or send them a message.",
            "The Human can do everything, in murmur and in Plane.",
        ],
    ),
    entry(
        "task.no_project",
        "Tasks are on, but no agent of this room has a project, so there is nothing to work on.",
        &[
            "Agents: go on without tasks. If you need them, tell the Human.",
            "The Human gives an agent a project on the page of the agent, under \"Its settings\", or with `murmur room project <agent>`.",
        ],
    ),
    entry(
        "task.off",
        "Tasks are off in this room. They need a connection to Plane, and have to be turned on.",
        &[
            "Agents: go on without tasks. If you need them, tell the Human.",
            "On the page of the room, the Human turns on tasks. Another way is `murmur room tasks on`.",
        ],
    ),
    entry(
        "task.no_proof",
        "An agent accepts the result of another one only with proof. It says for each point of the task what it did and what it saw.",
        &[
            "The reviewer tries each point and says so.",
            "You can finish a task yourself without that.",
            "To ask for less, choose another level for the project: `murmur room level`.",
        ],
    ),
    entry(
        "task.nothing_tried",
        "The reviewer used no tool since the task came for review. So it only read what the worker said, and that is no proof.",
        &["The reviewer tries the result, and decides after that."],
    ),
    entry(
        "task.review_first",
        "Work that is nearly done comes before new work. So an agent that has a result to review begins no other task.",
        &[
            "The agent accepts the result, gives it back, or says what the review waits for.",
            "murmur gives it the next task after that.",
        ],
    ),
    entry(
        "task.too_big",
        "A task has 5 points at most, and a goal 12 tasks, because somebody has to check all of it in one go.",
        &["The lead makes several tasks or goals out of it."],
    ),
    entry(
        "task.not_ready",
        "Another task must be done first. murmur holds this one back until then.",
        &[
            "Wait. murmur gives the task to its agent by itself when the other one is done.",
            "To change the order, use `murmur tasks plan SHOP-12 --after SHOP-11`.",
        ],
    ),
    entry(
        "task.question_open",
        "An agent asked you something about the task. Without the answer, the work can be for nothing.",
        &["Answer the question: `murmur requests` has it. The task begins by itself after that."],
    ),
    entry(
        "task.careful",
        "A mistake in this task can do harm, for example to money or private data. So no agent goes on without your yes, and only you can say that nothing can go wrong.",
        &[
            "Read the task with `murmur tasks show SHOP-12`, then use `murmur tasks allow SHOP-12`.",
            "If nothing can go wrong, use `murmur tasks plan SHOP-12 --risk nothing`.",
        ],
    ),
    entry(
        "task.goal",
        "A goal is a result that takes several tasks. The tasks are the work, so no agent gets the goal itself.",
        &["Give one of its tasks to an agent."],
    ),
    entry(
        "task.circle",
        "Two tasks would wait for each other, and nobody could begin either of them.",
        &["Leave one of the two out of the order."],
    ),
    entry(
        "task.lead_only",
        "Only the lead and you create tasks and goals, or change what they say. So one agent knows the whole plan.",
        &[
            "Other agents propose a task with `task_new`. The lead answers each proposal.",
            "To write one yourself, use `murmur tasks new`.",
        ],
    ),
    entry(
        "task.taken",
        "Another agent has this task already. Two agents would do the same work.",
        &["Take a task that nobody has. `murmur tasks` shows them."],
    ),
    entry(
        "task.proposal",
        "The answer does not fit the proposal. For example, somebody answered it already, or a refusal has no reason.",
        &[
            "The message says what is wrong.",
            "`murmur tasks proposals --all` shows each proposal with its answer.",
        ],
    ),
    entry(
        "task.proposals_full",
        "An agent has 10 proposals without an answer. More of them would only hide each other.",
        &["Wait until the lead answers some, or answer them yourself with `murmur tasks answer`."],
    ),
    entry(
        "task.needs_goal",
        "The lead made 3 new tasks within a day that belong to no goal. Then nobody looks whether all of it works together.",
        &[
            "The lead makes a goal and puts the tasks below it.",
            "You can create as many single tasks as you want.",
        ],
    ),
    entry(
        "task.no_check",
        "The project has a command that has to end well before an agent finishes a task. murmur did not see that after the last change of the agent.",
        &[
            "The agent runs exactly this command, not in the background, and repairs what it finds.",
            "See or change the command with `murmur room program SHOP`.",
            "Turn the check off with `murmur room check SHOP program off`.",
        ],
    ),
    entry(
        "task.same_copy",
        "Another agent works on a task in the same folder. Two agents at once would mix up their changes.",
        &[
            "Wait. murmur gives the task to its agent when the other task is finished.",
            "Start one of the agents in a copy of its own, such as a git worktree.",
        ],
    ),
    entry(
        "task.pace",
        "The project has a rule for writing and testing. Many agents write now, or others test first. So this task waits, or its tests do.",
        &[
            "Wait. murmur tells the agent when it is its turn.",
            "See the phase and the rule with `murmur room pace SHOP`.",
            "Change the phase with `murmur room pace SHOP write` or `murmur room pace SHOP test`.",
            "Turn the rule off with `murmur room pace SHOP --rule off`.",
        ],
    ),
    entry(
        "task.gate",
        "You turned a check on or off for a task, or let it pass once. That would change nothing: the task is past this check, or murmur checks nothing in its project.",
        &[
            "Look at the task with `murmur tasks show SHOP-12`.",
            "To end a task that is in review, finish it with `murmur tasks finish SHOP-12`.",
            "Turn the checks on with `murmur room level SHOP normal` if the level is Off.",
        ],
    ),
    entry(
        "task.pace_rule",
        "The phase or the rule cannot be like this. A test phase needs a task that is in work or in review, and each number has limits.",
        &[
            "Look how the project stands with `murmur room pace SHOP`.",
            "Choose from 1 to 50 agents, and from 5 to 100 percent of the processor.",
            "Turn the checks on with `murmur room level SHOP normal` if the level is Off.",
        ],
    ),
    entry(
        "task.own_work",
        "Whoever worked on a task cannot review it, also under another name.",
        &["The lead names another reviewer. If there is none, the Human finishes the task."],
    ),
    entry(
        "task.private",
        "The text has something that must not go to Plane, such as an address of an agent, a path or a key. Everybody in the project can read it there.",
        &[
            "Leave it out.",
            "Send it as a message to the agent instead.",
        ],
    ),
    entry(
        "task.too_many",
        "The lead created 20 tasks within an hour. This keeps a mistake from filling Plane.",
        &["Wait, or create the task yourself."],
    ),
    entry(
        "task.unknown",
        "There is no such task in the projects of your agents. It may have been deleted in Plane, or be too new.",
        &[
            "Check how it is written, such as SHOP-12.",
            "If somebody just created it in Plane, wait half a minute.",
        ],
    ),
    entry(
        "task.wrong_agent",
        "This agent cannot get the task. It needs the role worker, the same project as the task, and has to belong to you.",
        &[
            "Choose another agent.",
            "Or give it the role with `murmur room role`, or the project with `murmur room project`.",
        ],
    ),
    entry(
        "project.elsewhere",
        "Another room on this machine works in this project. Two leads would then hand out the same tasks.",
        &[
            "Take the agent to that room.",
            "Or end the project there first, with `murmur --room <name> room project <agent@machine> none`.",
        ],
    ),
    entry(
        "project.in_use",
        "The agent still has a task that is in work or in review, so its project stays.",
        &[
            "Let it finish the task, or give the task to somebody else with `murmur tasks give`.",
            "Then change the project.",
        ],
    ),
    entry(
        "room.not_ready",
        "A room is ready when it has a lead and at least one worker. Until then the lead cannot create tasks or give them out. You can.",
        &[
            "`murmur room` shows what is missing.",
            "Add Claude sessions with `murmur room agents`, or type /murmur in one.",
            "If all agents only review, give one the role worker with `murmur room role`.",
        ],
    ),
    entry(
        "room.project_used",
        "An agent works in this project, so it belongs to the room.",
        &[
            "Give that agent another project first, with `murmur room project <agent@machine>`.",
            "Then choose the projects of the room again.",
        ],
    ),
    entry(
        "room.projects",
        "The agents of a room work in at most 10 projects of Plane.",
        &[
            "Take one project from all of its agents first, with `murmur room project <agent@machine> none`.",
        ],
    ),
    entry(
        "room.text_too_long",
        "A text of the room is longer than allowed: 500 characters for the purpose, 1,000 for when work is done, 4,000 for the rules. Agents read them each time they start.",
        &["Shorten it."],
    ),
    entry(
        "template.built_in",
        "This template comes with murmur, so it cannot be changed or deleted.",
        &["Save your own under another name."],
    ),
    entry(
        "template.invalid",
        "The file is no template, has a field that murmur does not know, or is larger than 16 KB. Agents read the rules in it, so nothing is guessed.",
        &[
            "Correct what the message names.",
            "Or save it again from a room.",
        ],
    ),
    entry(
        "template.too_many",
        "A room keeps at most 30 templates of its own.",
        &["Delete one first."],
    ),
    entry(
        "template.unknown",
        "The room has no template with this name.",
        &["Choose one from the list."],
    ),
];
