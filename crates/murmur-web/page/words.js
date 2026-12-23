// Turns the daemon's values into plain words.

const POLICIES = {
  ask: ['Ask me first', 'You approve each message before it is delivered.'],
  auto: ['Deliver at once', 'The agent is woken by every message.'],
  inbox: ['Hold for later', 'The agent reads it on its next turn.'],
  block: ['Refuse', 'The sender is told it was rejected.'],
};

const DELIVERY = {
  queued: 'waiting for the other machine',
  received: 'held until its next turn',
  ready: 'being delivered',
  awaiting_approval: 'waiting for approval',
  delivered: 'delivered',
  rejected: 'rejected',
  expired: 'expired before delivery',
};

const NUMBERS = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine'];

const plural = (count, one, many) => `${count} ${count === 1 ? one : many || `${one}s`}`;
const spelled = (count) => NUMBERS[count] || String(count);
const at = (address) => `${address.agent}@${address.machine}`;
const idOf = (entry) => `${hex(entry.author)}.${entry.sequence}`;
const hex = (bytes) => bytes.map((byte) => byte.toString(16).padStart(2, '0')).join('');

function span(millis) {
  const minutes = Math.floor(Math.max(0, millis) / 60000);
  if (minutes < 1) return 'under a minute';
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return minutes % 60 ? `${hours} h ${minutes % 60} min` : `${hours} h`;
  return plural(Math.floor(hours / 24), 'day');
}

// The daemon's clock, so that a wrong clock on the phone changes nothing.
const now = () => Date.now() + state.skew;
const since = (millis) => span(now() - millis);
const ago = (millis) => (now() - millis < 60000 ? 'just now' : `${since(millis)} ago`);

function size(bytes) {
  const units = ['bytes', 'KB', 'MB', 'GB', 'TB'];
  let unit = 0;
  while (bytes >= 1000 && unit < units.length - 1) {
    bytes /= 1000;
    unit += 1;
  }
  return `${unit && bytes < 10 ? bytes.toFixed(1) : Math.round(bytes)} ${units[unit]}`;
}

const clock = (millis) =>
  new Date(millis).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });

function day(millis) {
  const date = new Date(millis);
  const today = new Date(now());
  const yesterday = new Date(now() - 86400000);
  if (date.toDateString() === today.toDateString()) return 'Today';
  if (date.toDateString() === yesterday.toDateString()) return 'Yesterday';
  return date.toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' });
}

// Who wrote a message. The machine comes from the log entry, which is signed.
const author = (item) => {
  const from = item.event.message.from;
  return from === 'user' ? `you on ${item.machine}` : `${from.agent}@${item.machine}`;
};

// The Claude session's own name. It is untrusted, so the address, which the
// daemon guarantees, is always shown next to it.
const titleOf = (agent) => clean(agent.title).trim() || agent.name;

// Names change, so a machine is looked up by its ID and shown by its present name.
function machineName(id) {
  const same = (other) => hex(other) === hex(id);
  const machine = state.status.machines.find((m) => same(m.id));
  if (machine) return machine.name;
  const joined = state.history.items.find((item) =>
    item.event.machine_joined && same(item.event.machine_joined.machine));
  return joined ? joined.event.machine_joined.name : null;
}

const receiver = (message) => `${message.to.agent}@${machineName(message.machine) || message.to.machine}`;
const target = (message) => (message.team ? `@${message.team} (${receiver(message)})` : receiver(message));

// What an agent is doing. An agent on an unreachable machine is never shown as
// running, whatever was last heard from it.
function condition(machine, agent) {
  if (!machine.online) return ['away', 'unreachable'];
  if (agent.status === 'working') return ['working', `working ${since(agent.since)}`];
  if (agent.status === 'idle') return ['idle', `idle ${since(agent.since)}`];
  return ['away', `not responding ${since(agent.since)}`];
}
