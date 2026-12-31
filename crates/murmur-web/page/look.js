// One icon, word and tone for every state, used everywhere it is shown.

const LOOKS = {
  delivery: {
    queued: ['CLOCK', 'Queued', 'plain', 'Waiting for the other machine to be reachable'],
    received: ['TRAY', 'Received', 'accent', "On the other machine, held for the agent's next turn"],
    ready: ['PAPER_PLANE_RIGHT', 'Waking agent', 'accent', 'On the other machine, about to be delivered'],
    awaiting_approval: ['HAND_PALM', 'Awaiting approval', 'warn', 'Waiting for somebody to allow it on the other machine'],
    // Not states of the message: they say what a ready one waits for.
    closed: ['CIRCLE_DASHED', 'Waits until Claude is opened', 'plain', 'Its Claude is closed. It gets this when that Claude is opened again'],
    away: ['WIFI_SLASH', 'Waits for its machine', 'plain', 'Its machine cannot be reached now. The agent gets this when it is back'],
    delivered: ['CHECKS', 'Delivered', 'plain', 'The agent has it'],
    rejected: ['PROHIBIT', 'Rejected', 'bad', "Denied, or blocked by the agent's receive policy"],
    expired: ['HOURGLASS', 'Expired', 'bad', 'It could not be delivered in time. Send it again'],
  },
  agent: {
    working: ['LIGHTNING', 'Working', 'agent'],
    idle: ['CHECK_CIRCLE', 'Idle', 'plain'],
    // Its last turn ended by an error, so it waits for somebody.
    stopped: ['WARNING', 'Stopped by an error', 'warn'],
    offline: ['CIRCLE_DASHED', 'Offline', 'plain'],
    unreachable: ['WIFI_SLASH', 'Unreachable', 'plain'],
  },
  policy: {
    ask: ['HAND_PALM', 'Ask', 'plain', 'You approve each message from another agent before it is delivered.'],
    auto: ['CHECK', 'Auto', 'plain', 'Messages are delivered and wake the agent immediately.'],
    inbox: ['TRAY', 'Inbox', 'plain', "Messages wait for the agent's next turn and never wake it."],
    block: ['PROHIBIT', 'Block', 'plain', 'Messages are rejected and the sender is told.'],
  },
};

// Whose words or work something is, with the class for the colour. The name is
// always written as well.
const ACTORS = { human: 'USER', agent: 'ROBOT', peer: 'CHAT_TEXT', guest: 'USERS_THREE' };

// Who wrote a message, seen from the conversation it is shown in.
function actorOf(who, item, author) {
  if (otherAuthor(item)) return 'guest';
  if (!author) return 'human';
  return author === who ? 'agent' : 'peer';
}

const UNKNOWN = ['CIRCLE_DASHED', 'Unknown', 'plain', 'This page does not know this state yet'];

function look(kind, name) {
  const [icon, word, tone, about] = LOOKS[kind][name] || (String(name).startsWith('until ')
    ? ['ARROWS_CLOCKWISE', `Waits ${name}`, 'warn', 'Machines with different versions of murmur do not work together. It goes out after the update'] : UNKNOWN);
  return { icon, word, tone, about };
}

// What keeps a message from its agent, or else how far it got.
function deliveryOf({ state: got, to }) {
  const until = ['queued', 'ready', 'received'].includes(got) && versionWait(to);
  if (until) return until;
  const found = ['ready', 'received'].includes(got) && agentAt(to);
  if (!found) return got;
  if (!found.machine.online) return 'away';
  return found.agent.status === 'offline' ? 'closed' : got;
}

// An agent on an unreachable machine is never shown as online.
function agentLook(machine, agent) {
  const turn = machine.online && agent.status === 'idle' && machine.facts && (machine.facts.turns || {})[agent.name];
  return look('agent', turn && turn.end && turn.end.error ? 'stopped' : machine.online ? agent.status : 'unreachable');
}

const SOURCES = { agent: 'set for this agent', room: 'set for the room', machine: 'set for its machine', default: 'the default' };

const attachmentLine = (file) => `${oneLine(file.name, 80)}, ${size(file.size)}`;
