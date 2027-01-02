// What the page knows about the room, and what the Human has open.

const VIEWS = [
  ['Home', 'TRAY'],
  ['Messages', 'CHAT_TEXT'],
  ['Tasks', 'CHECK_SQUARE'],
  ['Agents', 'ROBOT'],
  ['Rooms', 'STACK'],
  ['Machines', 'DESKTOP'],
  ['Clipboard', 'CLIPBOARD_TEXT'],
  ['Settings', 'GEAR'],
];
// What the Human reads. A browser remembers the other name.
const SHOWN_AS = { Home: 'Inbox', Messages: 'Chats' };
const nameOfView = (view) => SHOWN_AS[view] || view;
// A group of them begins here.
const BEGINS = new Set(['Rooms', 'Clipboard']);
// Views that are parts of one in the navigation, which is the first of them.
const SHARED = new Map([['Clipboard', ['Clipboard', 'Transfers']]]);
// Views that share the place of another one in the navigation. `Work` is that of
// one agent, so only `openAgent` leads to it. `Task` and `Plane` are not in it
// either. `More` lists what a narrow screen has no room for.
const PARTS = new Map([['Transfers', 'Clipboard'], ['Work', 'Agents'], ['Task', 'Tasks'], ['Plane', 'Settings'], ['Text', 'Settings'], ['Guide', 'Home'], ['Search', 'Home'], ['Router', 'Messages'], ['Machine', 'Machines'], ['Terminal', 'Machines'], ['Shared', 'Rooms']]);
const tabOf = (view) => PARTS.get(view) || view;
const GUIDE = 'Set up your room';
// Whether the Inbox shows what the room still needs, and so nothing else has to say it.
const isGuided = () => Boolean(state.guide && state.guide.on_home);
// As in the list at the side. The numbers open them in this order.
const TABS = VIEWS;
const iconOfView = (name) => (VIEWS.find(([view]) => view === tabOf(name)) || [])[1] || 'TRAY';
// Names that older versions used. Browsers still remember them.
const FORMER = new Map([['Overview', 'Agents'], ['Conversations', 'Messages'], ['Approvals', 'Home'], ['Inbox', 'Home']]);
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
  // Whether the page of the room is open, and whether that was opened from
  // elsewhere, to go back there.
  opened: false,
  direct: false,
  // Those for rooms, or null until they were read.
  templates: null,
  // What new rooms begin with: { password, pin }, whether each is set.
  defaults: null,
  // The ID of the machine whose page or terminal is open.
  machine: null,
  overlay: null,
  menu: null,
  // What was done last and can be taken back, see `offerUndo`.
  undo: null,
  // When the status came, by the clock of the machine.
  seen: 0,
  // The agent or group under dragged files, if any.
  drag: { active: false, target: null },
};

function applyStatus(reply) {
  state.skew = reply.now - Date.now();
  state.phone = reply.phone;
  state.unlocked = reply.unlocked;
  state.isHere = Boolean(reply.here);
  const old = state.status;
  state.status = reply.status;
  state.seen = reply.now;
  state.guide = reply.guide || null;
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
  [...reply.problems].reverse().forEach(takeProblem);
  endWarnings();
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
    if (overlay.held) overlay.held.forEach(follow);
  }
}

const isOver = (transfer) => transfer.failed || transfer.done >= transfer.total;
const isOnline = () => state.connection === 'online';
// One for all rooms and machines of the Human. Somebody who was only invited may have none.
const hasPassword = () => Boolean(state.status && state.status.login && state.status.login.has_password);
// The one agent of the Human that is in no room. Older versions say nothing about it.
const routerNow = () => (state.status && state.status.router) || { state: 'off' };
const isLocked = () => Boolean(state.status && state.status.pin_set && !state.unlocked);

// Why nothing can be changed right now.
const blocked = () => ({
  connecting: 'Still connecting to the murmur daemon',
  offline: 'Not connected to the murmur daemon',
}[state.connection] || null);

const machines = () => (state.status ? state.status.machines : []);
const machineById = (id) => machines().find((machine) => hex(machine.id) === id);

function agentAt(recipient) {
  const wanted = address(recipient);
  const machine = machines().find((other) => other.name === wanted.machine);
  const agent = machine && machine.agents.find((other) => other.name === wanted.agent);
  return agent ? { machine, agent } : null;
}

const allAgents = () => machines().flatMap((machine) =>
  machine.agents.map((agent) => `${agent.name}@${machine.name}`));

// How the room is set up. The computer leaves out what nobody has set.
const NOTHING_SET = {
  purpose: {}, done: {}, rules: {}, language: 'en', approval: null, agents: [], tasks: false, projects: [], finisher: 'reviewer', lead_begins: false, lacks: [],
};
const roomNow = () => ({ ...NOTHING_SET, ...(state.status && state.status.settings) });
// What an agent of this Human does here: { roles, project, counts }.
const workOf = (who) => roomNow().agents.find(({ agent }) => at(agent) === who);

// What counts for messages of other agents to this one, and where it is set. An agent's
// own setting goes before the room's, and that before its machine's.
function reach(machine, { name, policy: { policy, source } }) {
  const { approval } = roomNow();
  const isOfRoom = source !== 'agent' && approval && (workOf(`${name}@${machine.name}`) || {}).counts;
  return isOfRoom ? [approval, 'room'] : [policy, source];
}
const NEEDS = { lead: 'a lead', worker: 'a worker' };
// What the room still needs before its lead can give out work, or null.
const roomLacks = () => Object.keys(NEEDS).filter((what) => roomNow().lacks.includes(what)).map((what) => NEEDS[what]).join(' and ') || null;

// Groups that a message can go to: everybody, and the agents of each project.
const EVERYBODY = '@all';
const groupOfKey = (key) => `@${key.toLowerCase()}`;
const projectOfGroup = (group) => roomNow().projects.find(({ key }) => groupOfKey(key) === group);
const groups = () => [...(allAgents().length ? [EVERYBODY] : []), ...roomNow().projects.map(({ key }) => groupOfKey(key))];
const inGroup = (group) => (group === EVERYBODY ? allAgents()
  : roomNow().agents.filter(({ project }) => project && groupOfKey(project) === group).map(({ agent }) => at(agent)));
function aboutGroup(group) {
  if (group === EVERYBODY) return 'Every agent of the room';
  const project = projectOfGroup(group);
  return project ? `Agents that work on the Plane project ${project.key}` : 'Not there any more';
}
// What a chat is called where there is room for it. `@all` is for typing.
function talkTitle(who) {
  if (who === EVERYBODY) return `Whole room${state.status && state.status.room ? `: ${state.status.room}` : ''}`;
  const project = isGroup(who) && projectOfGroup(who);
  return project ? `Project: ${project.key}` : titleOf(who);
}
const recipients = () => [...groups(), ...allAgents()];

// Whether only messages are left of an agent or a group. A machine that is away
// may not have told its agents yet, so they are not taken for removed.
const isRemoved = (who) => sorted.byName.has(who) && isGone(who);
function isGone(who) {
  if (!state.status || !state.status.room) return false;
  if (isGroup(who)) return !groups().includes(who);
  const machine = machines().find((other) => other.name === address(who).machine);
  return !machine || (!agentAt(who) && Boolean(machine.is_this || machine.facts || machine.agents.length));
}

// The agent's title, which is untrusted, or its name without one.
const titleOfAgent = (agent) => oneLine(agent.title, 80) || agent.name;

// The name to show for an agent or group. Titles are known only in the room that
// is shown, and another one can have an agent with the same address.
function titleOf(recipient, room = here.id) {
  if (isGroup(recipient)) return recipient;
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

const openApprovals = () => (state.status ? state.status.approvals : []).filter(messageOf);
