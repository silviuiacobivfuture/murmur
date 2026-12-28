// The states of herdr, and which one an agent has.

const STATES = {
  // Something waits for the Human.
  blocked: { order: 4, dots: '●', symbols: '×' },
  // It answered, and nobody has looked yet.
  done: { order: 3, dots: '●', symbols: '✓' },
  working: { order: 2, dots: '●', symbols: '◐' },
  idle: { order: 1, dots: '○', symbols: '○' },
  // It or its machine cannot be reached.
  unknown: { order: 0, dots: '·', symbols: '·' },
};

// The status of the sessions that are not shown, by ID.
const others = { known: new Map(), at: 0 };
const OTHERS_EVERY = 20000;

// One after the other, so that they never take more than one connection.
async function lookAtOthers() {
  if (document.hidden || !isOnline() || Date.now() - others.at < OTHERS_EVERY) return;
  // A minute more than usual, unless all have answered before.
  others.at = Date.now() + MINUTE;
  const ids = sessions().filter((session) => !session.is_shown).map(({ id }) => id);
  for (const id of others.known.keys()) if (!ids.includes(id)) others.known.delete(id);
  for (const id of ids) {
    try {
      others.known.set(id, (await call('status', undefined, 25000, id)).status);
    } catch {
      // The last known state stays, and the next round asks again.
    }
  }
  others.at = Date.now();
  if (ids.length) draw();
}

// Whom something concerns: who waits, or for the Human's own message its receiver.
function concerns({ what }) {
  if (what.kind === 'leaderless') return at(what.agent);
  return whoWaits(what) || (what.kind === 'approval' ? receiverOf(messageOf(what.item)) : null);
}

// In the first pane that shows the agent. Twice the same choices would get mixed up.
const askedIn = (pane) => (pane.agent && visiblePanes().find((one) => whoIn(one) === whoIn(pane)) === pane ? waitsOf(here.id, whoIn(pane)) : []);
const waitsOf = (session, who) => blocking().filter((entry) => entry.session === session
  && entry.what.kind !== 'leaderless' && concerns(entry) === who);
const answersOf = (session, who) => newAnswers().filter((entry) => entry.session === session && answererOf(entry) === who);
// As entries name the shown session.
const entrySession = (id) => (id === spaceId() ? here.id : id);

function stateOf(session, machine, agent) {
  const who = `${agent.name}@${machine.name}`;
  if (waitsOf(entrySession(session), who).length) return 'blocked';
  if (!machine.online || agent.status === 'offline') return 'unknown';
  if (agent.status === 'working') return 'working';
  return answersOf(entrySession(session), who).length ? 'done' : 'idle';
}

// The agents of a session: { session, machine, name, who, title, state, … }.
function agentsOf(session) {
  const status = session === spaceId() ? state.status : others.known.get(session);
  if (!status) return [];
  return status.machines.flatMap((machine) => machine.agents.map((agent) => ({
    session, machine: hex(machine.id), place: machine.name, name: agent.name, who: `${agent.name}@${machine.name}`,
    title: titleOfAgent(agent), state: stateOf(session, machine, agent), agent, human: otherOf(machine),
  })));
}

const everyAgent = () => allSpaces().flatMap(({ id }) => agentsOf(id));
const byPriority = (agents) => [...agents].sort((a, b) => STATES[b.state].order - STATES[a.state].order);

// The most urgent state in a session.
function stateOfSpace({ id, waiting }) {
  const [first] = byPriority(agentsOf(id));
  if (first) return first.state;
  return waiting ? 'blocked' : 'unknown';
}

// What waits in the shown session and belongs to no agent of it.
const strays = () => blocking().filter((entry) => entry.session === here.id
  && (entry.what.kind === 'leaderless' || !concerns(entry) || !agentAt(concerns(entry))));

// Goes to the oldest thing that waits, wherever it is.
function openWaiting() {
  const [first] = blocking();
  const [answer] = newAnswers();
  if (first) openEntry(first);
  else if (answer) showAgent(answer.session, answererOf(answer));
  else addDone('Nothing waits for you');
}

function openEntry(entry) {
  const who = entry.what.kind !== 'leaderless' && concerns(entry);
  if (who && (entry.session !== here.id || agentAt(who))) showAgent(entry.session, who);
  else openOverlay({ kind: 'herdr-card', key: keyOf(entry), view: cardOverlay });
}

function cardOverlay({ key }) {
  const entry = blocking().find((one) => keyOf(one) === key);
  return entry && [overlayTitle(titleOfWaiting(entry)), waitingCard(entry, null)];
}
