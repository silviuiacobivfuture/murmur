// What the map says: who is there, what each agent does, and who talks to whom.

// A line stays this long after its message.
const TALK_LASTS = 5 * MINUTE;
const MAX_LINES = 8;
// From this number of agents on, those that do nothing are together behind one line.
const MANY = () => (isPhone() ? 12 : 30);

// By room and agent: what waits for the Human. The cards in the Inbox say what it is.
function waitingAgents() {
  const all = new Set();
  for (const { room, what } of blocking()) {
    const who = whoWaits(what);
    if (who) all.add(`${room} ${who}`);
  }
  return all;
}

// The last messages between two agents of the shown room, newest first. Each is
// { key, from, to, waits }.
function talksNow() {
  const found = new Map();
  const add = (item) => {
    const message = messageOf(item);
    const from = message && authorOf(item, message);
    const to = message && receiverOf(message);
    if (!from || from === to || !agentAt(from) || !agentAt(to)) return;
    const pair = [from, to].sort().join(' ');
    if (!found.has(pair)) found.set(pair, { key: idOf(item.id), pair, from, to, waits: item.state === 'awaiting_approval', at: item.timestamp.millis });
  };
  openApprovals().forEach(add);
  for (let i = log.sorted.length - 1; i >= 0 && now() - log.sorted[i].timestamp.millis < TALK_LASTS; i -= 1) add(log.sorted[i]);
  return [...found.values()].sort((a, b) => b.at - a.at).slice(0, MAX_LINES);
}

// Moves that wait for a machine that is off: { id, agent, machine, to, … }.
const movesWaiting = () => ((state.status && state.status.waiting) || [])
  .filter(({ change }) => change && change.request === 'arrange' && change.ask === 'move_agent')
  .map((one) => ({ ...one, agent: one.change.agent, to: one.change.to }));
const roomNamed = (id) => (rooms().find((room) => room.id === id || room.name === id) || { name: 'another room' }).name;

const SHOWN_AS = { working: 'works', stopped: 'stopped', idle: 'idle', offline: 'off', unreachable: 'off' };

// One agent as the map shows it. `is` is works, waits, stopped, idle or off.
function agentFacts(machine, agent, waiting, talks) {
  const to = `${agent.name}@${machine.name}`;
  const seen = agentLook(machine, agent);
  const talk = talks.find(({ from }) => from === to);
  const moves = movesWaiting().find((one) => one.agent === agent.name && one.machine === machine.name);
  const waits = waiting.has(`${here.id} ${to}`);
  const is = waits ? 'waits' : seen.tone === 'warn' ? 'stopped' : machine.online ? SHOWN_AS[agent.status] || 'idle' : 'off';
  const activity = is === 'works' ? oneLine(agent.activity, 120) || 'Working' : seen.word;
  let words = activity;
  if (waits) words = talk && talk.waits ? `Waits, to ${titleOf(talk.to)}` : 'Waits for you';
  else if (moves) words = `Moves to ${roomNamed(moves.to)} later`;
  else if (talk && is !== 'stopped') words = `To ${titleOf(talk.to)}${is === 'works' ? ` · ${activity}` : ''}`;
  return {
    to, title: titleOfAgent(agent), is, words, icon: waits ? 'HAND_PALM' : seen.icon, isLead: isLead(to), subagents: subagentsOf(machine, agent.name).length,
    isQuiet: ['idle', 'off'].includes(is) && !moves && !isLead(to) && !talks.some(({ from, to: other }) => from === to || other === to),
  };
}

const WORDS = [['works', 'LIGHTNING', 'work', 'works'], ['waits', 'HAND_PALM', 'wait for you', 'waits for you'], ['stopped', 'WARNING', 'stopped', 'stopped'], ['idle', 'CHECK_CIRCLE', 'idle', 'idle'], ['off', 'WIFI_SLASH', 'offline', 'offline']];
// How many there are of each, which also says what the marks mean.
const countsOf = (all) => WORDS.map(([is, glyph, many, one]) => [is, glyph, all.filter((other) => other.is === is).length, many, one]).filter(([, , count]) => count > 0);

// The agents of a room that is not shown, or null if its daemon does not tell.
function membersOf(room, waiting) {
  if (!room.members || !room.members.length) return null;
  return room.members.flatMap((machine) => machine.agents.map((agent) => {
    const to = `${agent.name}@${machine.name}`;
    const is = waiting.has(`${room.id} ${to}`) ? 'waits' : !machine.online ? 'off' : agent.is_stopped && agent.status === 'idle' ? 'stopped' : SHOWN_AS[agent.status] || 'idle';
    return { to, is };
  }));
}
