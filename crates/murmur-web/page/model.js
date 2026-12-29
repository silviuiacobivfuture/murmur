// What the page knows about the room, and what the Human has open.

const VIEWS = [
  ['Home', 'HOUSE'],
  ['Agents', 'ROBOT'],
  ['Tasks', 'CHECK_SQUARE'],
  ['Messages', 'CHAT_TEXT'],
  ['Teams', 'USERS_THREE'],
  ['Clipboard', 'CLIPBOARD_TEXT'],
  ['Transfers', 'ARROWS_DOWN_UP'],
  ['Settings', 'GEAR'],
  ['Rooms', 'STACK'],
];
// Views that share the place of another one in the navigation. `Work` is that of
// one agent, so only `openAgent` leads to it. `Task` and `Plane` are not in it
// either.
const PARTS = new Map([['Teams', 'Messages'], ['Transfers', 'Clipboard'], ['Work', 'Agents'], ['Tasks', 'Agents'], ['Task', 'Agents'], ['Plane', 'Settings'], ['Rooms', 'Settings']]);
const tabOf = (view) => PARTS.get(view) || view;
const TABS = VIEWS.filter(([view]) => !PARTS.has(view));
// Names that older versions used. Browsers still remember them.
const FORMER = new Map([['Overview', 'Agents'], ['Conversations', 'Messages'], ['Approvals', 'Home']]);
const viewCalled = (name) => FORMER.get(name) || name;

// Finished transfers kept for reference.
const MAX_TRANSFERS = 100;

const state = {
  phase: 'loading', // loading, unpaired or ready
  connection: 'connecting', // connecting, online or offline
  offline: null, // why it is offline
  // The last known state. It is kept while disconnected.
  status: null,
  skew: 0,
  // The name of this device, as it was paired.
  phone: null,
  unlocked: false,
  // Whether this browser is on the machine that serves the page.
  isHere: false,
  storage: null,
  nets: null,
  // Most recent first.
  transfers: [],
  view: 'Home',
  // The team or room whose page is open in its view, and whether that was opened
  // from elsewhere, to go back there.
  opened: null,
  direct: false,
  // Those for teams, or null until they were read.
  templates: null,
  overlay: null,
  menu: null,
  // What was done last and can be taken back, see `offerUndo`.
  undo: null,
  // The agent or team under dragged files, if any.
  drag: { active: false, target: null },
};

function applyStatus(reply) {
  state.skew = reply.now - Date.now();
  state.phone = reply.phone;
  state.unlocked = reply.unlocked;
  state.isHere = Boolean(reply.here);
  const old = state.status;
  state.status = reply.status;
  noteRoom(reply.status);
  dropNotes(reply.status);
  for (const transfer of reply.status.transfers) moved(transfer);
  const rename = followNames(old, reply.status);
  updateOutbox(reply.status);
  if (rename) {
    sortThreads(true);
    renamed(rename);
    log.renamed = true;
    loadHistory();
  }
  for (const problem of [...reply.problems].reverse()) {
    if (problem.at > seenUntil()) addProblem('A background task failed', problem, problem.at);
  }
  const { overlay } = state;
  if (overlay && overlay.kind === 'pair') {
    const fresh = reply.status.phones.find((phone) => !overlay.known.includes(phone));
    if (fresh) {
      state.overlay = null;
      addDone(`Paired the device ${fresh}`);
    }
  }
}

function moved(transfer) {
  const place = state.transfers.findIndex((known) => known.id === transfer.id);
  if (place >= 0) state.transfers[place] = transfer;
  else state.transfers.unshift(transfer);
  if (state.transfers.length > MAX_TRANSFERS) {
    const old = state.transfers.findLastIndex(isOver);
    if (old >= 0) state.transfers.splice(old, 1);
  }
}

// Keeps whatever the Human has open or written with an agent that has a new name.
function renamed(rename) {
  renameTalk(rename);
  for (const place of here.recent) if (place.room === here.id) place.who = rename(place.who);
  const follow = (action) => { if (action.kind === 'send') action.to = rename(action.to); };
  for (const action of pending.values()) follow(action);
  for (let overlay = state.overlay; overlay; overlay = overlay.under) {
    if (overlay.kind === 'team') overlay.chosen = overlay.chosen.map(rename);
    if (overlay.held) overlay.held.forEach(follow);
  }
}

const isOver = (transfer) => transfer.failed || transfer.done >= transfer.total;
const isOnline = () => state.connection === 'online';
const isLocked = () => Boolean(state.status && state.status.pin_set && !state.unlocked);

// Why nothing can be changed right now.
const blocked = () => ({
  connecting: 'Still connecting to the murmur daemon',
  offline: 'Not connected to the murmur daemon',
}[state.connection] || null);

const machines = () => (state.status ? state.status.machines : []);
const teams = () => (state.status ? state.status.teams : []);
const machineById = (id) => machines().find((machine) => hex(machine.id) === id);
const teamOf = (recipient) => teams().find((team) => `@${team.name}` === recipient);

function agentAt(recipient) {
  const wanted = address(recipient);
  const machine = machines().find((other) => other.name === wanted.machine);
  const agent = machine && machine.agents.find((other) => other.name === wanted.agent);
  return agent ? { machine, agent } : null;
}

const allAgents = () => machines().flatMap((machine) =>
  machine.agents.map((agent) => `${agent.name}@${machine.name}`));
const recipients = () => [...teams().map((team) => `@${team.name}`), ...allAgents()];

// Whether only messages are left of an agent or a team. A machine that is away
// may not have told its agents yet, so they are not taken for removed.
function isRemoved(who) {
  if (!state.status || !state.status.room || !sorted.byName.has(who)) return false;
  if (isTeam(who)) return !teamOf(who);
  const machine = machines().find((other) => other.name === address(who).machine);
  return !machine || (!agentAt(who) && Boolean(machine.is_this || machine.facts || machine.agents.length));
}

// The agent's title, which is untrusted, or its name without one.
const titleOfAgent = (agent) => oneLine(agent.title, 80) || agent.name;

// The name to show for an agent or team. Titles are known only in the room that
// is shown, and another one can have an agent with the same address.
function titleOf(recipient, room = here.id) {
  if (isTeam(recipient)) return recipient;
  if (room !== here.id) return address(recipient).agent;
  const found = agentAt(recipient);
  return found ? titleOfAgent(found.agent) : address(recipient).agent;
}

// The policy of a machine, or null for the default. One with 0.1.6 or older does
// not say, but an agent without its own reveals it. Undefined if there is none.
function machinePolicy(machine) {
  const known = machine.facts && machine.facts.policy;
  if (known) return known.source === 'default' ? null : known.policy;
  const agent = machine.agents.find((other) => other.policy.source !== 'agent');
  if (!agent) return undefined;
  return agent.policy.source === 'machine' ? agent.policy.policy : null;
}

// Which agents the policy of a machine is for.
const policyReach = ({ agents }) => (agents.length && agents.every((agent) => agent.policy.source === 'agent')
  ? 'for new agents. Each one below has its own, which counts instead'
  : 'for agents without their own');

const openApprovals = () => (state.status ? state.status.approvals : []).filter(messageOf);
