// The way of work of the projects, as the daemon tells it. It is read when one of its
// screens is shown and something about the tasks changed, and never else.

const flows = { turn: 0, sign: '', busy: false, found: null, failure: null };

async function loadFlows(sign) {
  const { turn } = here;
  Object.assign(flows, { busy: true, sign, turn });
  let found = { failure: null };
  try {
    found.found = await call('asks/task', { ask: 'flow', project: null });
  } catch (failure) {
    found = { failure };
  }
  if (turn !== here.turn) return;
  if (found.failure && isPinMissing(found.failure)) found = { failure: null, sign: '' };
  Object.assign(flows, found, { busy: false });
  draw();
}

// What was read last. It stays while it is read again.
function flowsNow() {
  if (flows.turn !== here.turn) Object.assign(flows, { turn: here.turn, sign: '', busy: false, found: null, failure: null });
  const { projects, finisher } = roomNow();
  const now10 = Math.floor(now() / 600000);
  const sign = JSON.stringify([openTasks(), projects, finisher, plane() && plane().problem, now10]);
  if (isOnline() && !isLocked() && !flows.busy && flows.sign !== sign) loadFlows(sign);
  return flows;
}
const readAgain = () => {
  flows.sign = '';
  draw();
};
const flowOf = (key) => ((flows.found && flows.found.projects) || []).find(({ project }) => project === key) || null;
const tasksOf = (flow) => flow.stages.flatMap(({ tasks }) => tasks);
const taskIn = (flow, key) => tasksOf(flow).find((task) => task.key === key) || openTasks().find((task) => task.key === key) || null;
const nameOfTask = (flow, key) => {
  const task = taskIn(flow, key);
  return task ? plainLine(task.title, 100) : key;
};

// How long something takes, as `span` says it since a moment.
const lasts = (millis) => span(now() - millis);

// The same names as in murmur-proto. A stage has an icon, a word and a tone.
const STAGES = {
  later: ['CLOCK', 'Later', 'plain'], to_do: ['CIRCLE_DASHED', 'To do', 'plain'], in_work: ['LIGHTNING', 'In work', 'agent'],
  review: ['CHECK_SQUARE', 'Review', 'accent'], you: ['BELL_RINGING', 'You finish it', 'warn'], done: ['CHECK_CIRCLE', 'Done', 'good'],
};
const stageLook = (name) => STAGES[name] || UNKNOWN;

// What only the Human can do, and the word that leads there.
const WANTED = {
  finish: ['The work is done. Look at it and finish it.', 'Look at it'], allow: ['Nobody begins it before you allow it.', 'Look at it'],
  refused: ['Plane did not take your change.', 'Look at it'], answer: ['It waits for your answer.', 'Answer'], message: ['The message with it needs your yes.', 'Answer'],
};

// Why a task does not go on, in a few words, and what helps.
const STUCK = {
  away: () => ['Its agent cannot be reached', 'It goes on when the agent is back.'],
  lead_away: () => ['The lead cannot be reached', 'Only the lead can go on with it.'],
  error: () => ['Its agent stopped with an error', 'Write to the agent to go on.'],
  interrupted: () => ['Its agent was interrupted', 'Write to the agent to go on.'],
  silent: () => ['Its agent says nothing about it', 'Ask the agent how far it is.'],
  refused: () => ['Plane did not take a change', 'Open the task to see it.'],
  outside: ({ what }) => [`Waits for ${plainLine(what, 90)}`, 'Nobody in the room can do that.'],
  rounds: ({ times }) => [`Given back ${plural(times, 'time', 'times')}`, 'Perhaps the task does not say well enough what you want.'],
  late: ({ due }) => [`Late: it was due on ${dayByUtc(due)}`, 'Ask the agent what is missing, or choose another day.'],
  longer: () => ['Takes much longer than usual', 'Ask the agent what is in the way.'],
};
const stuckWords = (one) => (STUCK[one.why] || (() => ['Does not go on', '']))(one);

// Whose turn it is, as something to show.
function turnMark({ turn, marks = [] }, lead) {
  if (!turn) return null;
  if (turn.turn === 'you') return badge('HAND_PALM', 'Your turn', 'warn');
  if (turn.turn === 'agent') return agentName(at(turn.agent), { kind: 'small soft' });
  if (turn.turn === 'lead') return lead ? agentName(at(lead), { kind: 'small soft' }) : badge('CROWN', 'Needs a lead', 'plain');
  if (turn.turn === 'plane') return badge('ARROWS_CLOCKWISE', 'On its way to Plane', 'plain');
  const waits = marks.find(({ mark }) => mark === 'waits');
  return badge('CLOCK', waits ? `Waits for ${plainLine(waits.what, 60)}` : 'Waits for something else', 'plain');
}
