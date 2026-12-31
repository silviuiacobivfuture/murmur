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
    expired: ['WARNING_CIRCLE', 'Not delivered in time', 'bad', 'Its agent could not be reached for too long'],
    taken: ['ARROW_BEND_UP_LEFT', 'Taken back', 'plain', 'The agent did not get it'],
  },
  agent: {
    working: ['LIGHTNING', 'Working', 'agent'],
    idle: ['CHECK_CIRCLE', 'Idle', 'plain'],
    // Its last turn ended by an error, so it waits for somebody.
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
function deliveryOf({ state: got, to, taken }) {
  if (taken) return 'taken';
  const until = ['queued', 'ready', 'received'].includes(got) && versionWait(to);
  if (until) return until;
  const found = ['ready', 'received'].includes(got) && agentAt(to);
  if (!found) return got;
  if (!found.machine.online) return 'away';
  return found.agent.status === 'offline' ? 'closed' : got;
}

// An agent on an unreachable machine is never shown as online.
const agentLook = (machine, agent) => stoppedOf(machine, agent) || look('agent', machine.online ? agent.status : 'unreachable');

// Errors as Claude Code names them: in words, and what helps.
const STOPS = {
  rate_limit: ['limit reached', 'Claude has used up what your plan allows for now. When the limit ends, write to it to go on.'],
  billing_error: ['billing', 'Claude could not be paid. Look at your plan, then write to it to go on.'],
  authentication_failed: ['signed out', 'Sign in with /login in its terminal, then write to it to go on.'],
  server_error: ['error at Claude', 'This usually passes. Write to it to go on.'],
  max_output_tokens: ['answer too long', 'Write to it to go on in smaller steps.'],
};

// An agent whose last turn did not end well, until it works again.
function stoppedOf(machine, agent) {
  const last = machine.online && agent.status === 'idle' && machine.facts && machine.facts.turns && machine.facts.turns[agent.name];
  if (!last || !last.end) return null;
  if (last.end === 'interrupted') return { icon: 'WARNING', word: 'Interrupted', tone: 'warn', about: 'Somebody stopped it. Write to it to go on.', at: last.at };
  if (!last.end.error) return null;
  const { kind } = last.end.error;
  const [word, about] = Object.hasOwn(STOPS, kind) ? STOPS[kind] : [oneLine(kind, 40).replaceAll('_', ' ') || 'an error', 'Write to it to go on.'];
  return { icon: 'WARNING_CIRCLE', word: `Stopped: ${word}`, tone: 'bad', about, at: last.at };
}

const SOURCES = { agent: 'set for this agent', room: 'set for the room', machine: 'set for its machine', default: 'the default' };

const attachmentLine = (file) => `${oneLine(file.name, 80)}, ${size(file.size)}`;
