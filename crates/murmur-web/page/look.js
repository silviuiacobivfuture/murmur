// One icon, word and tone for every state, used everywhere it is shown.

const LOOKS = {
  delivery: {
    queued: ['CLOCK', 'Queued', 'plain', 'Waiting for the other machine to be reachable'],
    received: ['TRAY', 'Received', 'accent', "On the other machine, held for the agent's next turn"],
    ready: ['LIGHTNING', 'Waking agent', 'accent', 'On the other machine, about to be delivered'],
    awaiting_approval: ['HAND_PALM', 'Awaiting approval', 'warn', 'Waiting for somebody to allow it on the other machine'],
    delivered: ['CHECKS', 'Delivered', 'good', 'The agent has it'],
    rejected: ['PROHIBIT', 'Rejected', 'bad', "Denied, or blocked by the agent's receive policy"],
    expired: ['HOURGLASS', 'Expired', 'bad', 'It could not be delivered in time. Send it again'],
  },
  agent: {
    working: ['LIGHTNING', 'Working', 'accent'],
    idle: ['CHECK_CIRCLE', 'Idle', 'good'],
    offline: ['CIRCLE_DASHED', 'Offline', 'plain'],
    unreachable: ['WIFI_SLASH', 'Unreachable', 'plain'],
  },
  policy: {
    ask: ['HAND_PALM', 'Ask', 'warn', 'You approve each message from another agent before it is delivered.'],
    auto: ['LIGHTNING', 'Auto', 'accent', 'Messages are delivered and wake the agent immediately.'],
    inbox: ['TRAY', 'Inbox', 'plain', "Messages wait for the agent's next turn and never wake it."],
    block: ['PROHIBIT', 'Block', 'bad', 'Messages are rejected and the sender is told.'],
  },
};

const UNKNOWN = ['CIRCLE_DASHED', 'Unknown', 'plain', 'This page does not know this state yet'];

function look(kind, name) {
  const [icon, word, tone, about] = LOOKS[kind][name] || UNKNOWN;
  return { icon, word, tone, about };
}

// An agent on an unreachable machine is never shown as online.
const agentLook = (machine, agent) => look('agent', machine.online ? agent.status : 'unreachable');

const SOURCES = { agent: 'set for this agent', machine: 'set for its machine', default: 'the default' };

const attachmentLine = (file) => `${oneLine(file.name, 80)}, ${size(file.size)}`;
