// Changes that were accepted but have not taken effect yet, because the machine
// they are for is unreachable. They are shown as waiting, not as done.
//
// A change is one of these, with the machine's ID:
//   { change: 'decide', machine, message, allow, from }
//   { change: 'policy', machine, agent, policy, whose }  (agent null: all others)
//   { change: 'dismiss', machine, agent }

let outbox = [];

const replaces = (a, b) => a.change === b.change && a.machine === b.machine
  && a.agent === b.agent && a.message === b.message;

function addToOutbox(change) {
  outbox = outbox.filter((known) => !replaces(change, known));
  outbox.push(change);
}

// Drops everything that has taken effect.
function updateOutbox(status) {
  outbox = outbox.filter((change) => isWaiting(change, status));
}

function isWaiting(change, status) {
  // Answered on this screen, so it must not be asked again.
  if (change.change === 'decide') return status.approvals.some((item) => idOf(item.id) === change.message);
  const absent = status.machines.find((machine) => hex(machine.id) === change.machine && !machine.online);
  if (!absent) return false;
  if (change.change === 'policy' && change.agent === null) return true;
  const agent = absent.agents.find((other) => other.name === change.agent);
  if (!agent) return false;
  if (change.change === 'dismiss') return true;
  const own = agent.policy.source === 'agent' ? agent.policy.policy : null;
  return own !== change.policy;
}

const waitingAnswer = (key) => outbox.find((c) => c.change === 'decide' && c.message === key);
const waitingPolicy = (machine, agent) =>
  outbox.find((c) => c.change === 'policy' && c.machine === machine && c.agent === agent);
const isLeaving = (machine, agent) =>
  outbox.some((c) => c.change === 'dismiss' && c.machine === machine && c.agent === agent);
