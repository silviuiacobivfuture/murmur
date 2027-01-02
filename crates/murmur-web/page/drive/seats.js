// What can be set and run in one agent, and what murmur knows of it. The machine of the
// agent decides and does it, also if the agent belongs to another person who shares it.

// That machine has to be reached first.
const DRIVE_PATIENCE = 80000;
const MODEL_NOTE = 'A new model reads the whole conversation again once. That costs more than a usual step.';
const FOOTER_NOTE = 'The terminal of the agent can go on showing the old model.';
const ROUTER_NOTE = 'The router of this machine uses the model from its next step. If its Claude Code is older than 2.1.287, the model counts from the next start. The router has no / commands.';

// By the key of a seat: { state, failure, isBusy, mark, at }.
const known = new Map();

// An agent of this Human. Nothing for a group, one that left, and one of somebody else.
function seatOf(who) {
  const found = who && !isGroup(who) && agentAt(who);
  if (!found || found.machine.is_foreign) return null;
  const { machine, agent } = found;
  const tuned = ((factsOf(machine) || {}).tunes || {})[agent.name] || null;
  const to = { agent: agent.name, machine: machine.name };
  return {
    who, key: `${here.id} ${who}`, tuned, mark: tuned ? tuned.mark : 0, name: nameIn(who), isOff: !machine.online && machine.name,
    look: () => call('asks/drive', { ask: 'look', agent: to }, DRIVE_PATIENCE),
    action: (ask, body, more) => ({ kind: 'drive', path: 'asks/drive', patience: DRIVE_PATIENCE, who, body: { ask, agent: to, ...body }, ...more }),
  };
}

// An agent that somebody shares with full access.
function sharedSeat(one, { agent, machine, who }, refusalWords, owner) {
  return {
    who, key: `${one.key} ${who}`, tuned: null, mark: 0, name: who, one, owner, isOff: null,
    look: async () => {
      const { answer } = await call('asks/share', { ask: 'guest', machine, guest: { drive: { agent: agent.name } } }, DRIVE_PATIENCE, one.room);
      if (!answer.drive) throw refusalWords(answer.refused, one);
      return answer.drive;
    },
    action: (ask, body, { after, refuse, ...more }) => ({
      kind: 'drive', path: 'asks/share', room: one.room, patience: DRIVE_PATIENCE, who, refuse, ...more,
      body: { ask: 'guest', machine, guest: { act: { [ask]: { agent: agent.name, ...body } } } },
      after: ({ answer }) => (answer === 'done' ? after({ drive: 'began' }) : refuse(refusalWords(answer.refused, one))),
    }),
  };
}

const isLockedSeat = (seat) => !seat.one && isLocked();

// What is known, which is asked for again once something changed there.
function aboutSeat(seat) {
  const now = known.get(seat.key) || {};
  const isOld = !now.state || now.mark !== seat.mark;
  if (isOld && !now.isBusy && !now.failure && !isLockedSeat(seat) && !seat.isOff && isOnline()) setTimeout(() => lookAgain(seat));
  return now;
}

async function lookAgain(seat) {
  const before = known.get(seat.key) || {};
  if (before.isBusy) return;
  const { mark } = seat;
  known.set(seat.key, { ...before, isBusy: true, failure: null });
  const next = { ...before, isBusy: false, mark, failure: null };
  try {
    next.state = await seat.look();
  } catch (failure) {
    if (failure.code === LOCKED) state.unlocked = false;
    else next.failure = failure;
  }
  known.set(seat.key, next);
  // The facts of a guest have no mark, so the page looks until nothing is open any more.
  if (seat.one && next.state && next.state.runs.some(isOpenRun)) setTimeout(() => lookAgain(seat), 2000);
  draw();
}

const isOpenRun = ({ state: how }) => how === 'waits' || how === 'works';
const tuneWords = (tune) => [tune && tune.model, tune && tune.effort].filter(Boolean).map((text) => oneLine(text, 60)).join(' · ');

Object.assign(CARD_TEXTS, {
  drive: [({ failed }) => failed, ({ done = '' }, reply) => (reply && ['restarts', 'asks'].includes(reply.drive) ? '' : done)],
});
