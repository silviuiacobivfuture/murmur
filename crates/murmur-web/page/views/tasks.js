// Tasks, which are kept in Plane: a line for each of them, and the cards about them
// on Home. The list, the page of one task and that of Plane are in task-list.js,
// task.js and plane.js, which are loaded once somebody opens them.

const TASK_STATES = {
  later: ['CLOCK', 'Later', 'plain'],
  to_do: ['CIRCLE_DASHED', 'To do', 'plain'],
  in_work: ['LIGHTNING', 'In work', 'accent'],
  review: ['CHECK_SQUARE', 'Review', 'accent'],
  done: ['CHECK_CIRCLE', 'Done', 'good'],
  cancelled: ['PROHIBIT', 'Cancelled', 'plain'],
};
const taskState = (name) => TASK_STATES[name] || UNKNOWN;

// Why a task does not go on, by what matters most: in a list, in full, and
// whether only the Human can do something about it.
const MARKS = {
  needs_finish: ['BELL_RINGING', 'Ready for you', 'The work is done. Only you can finish it now.', true],
  foreign: ['BELL_RINGING', 'Written by somebody else', 'Somebody else wrote this in Plane. No agent begins it before you allow it.', true],
  asks_you: ['BELL_RINGING', 'Asks you', 'Its agent asked you something and waits for your answer.', true],
  needs_yes: ['BELL_RINGING', 'Needs your yes', 'The message with this task waits until you allow it.', true],
  error: ['WARNING', 'Stopped by an error', 'Claude stopped with an error. Write to its agent to go on.'],
  interrupted: ['WARNING', 'Interrupted', 'Its agent was interrupted. Write to it to go on.'],
  silent: ['WARNING', 'No news', 'Its agent stopped working and said nothing about this task. Ask it how far it is.'],
  agent_away: ['WIFI_SLASH', 'Agent away', 'Its agent cannot be reached now. It goes on when that is back.'],
  waits: ['CLOCK', 'Waits', 'Something else has to happen first.'],
};

// The mark of a task that counts most, or null.
function markOfTask({ marks }) {
  const name = Object.keys(MARKS).find((one) => marks.some(({ mark }) => mark === one));
  if (!name) return null;
  const { what, kind } = marks.find(({ mark }) => mark === name);
  const [glyph, word, about, isYours] = MARKS[name];
  return { name, glyph, word: what ? `Waits: ${oneLine(what, 80)}` : word, about: [about, what || kind].filter(Boolean).join(' '), isYours };
}

const TASK_GROUPS = { yours: 'Needs you', stuck: 'Does not go on', review: 'Review', in_work: 'In work', to_do: 'To do', later: 'Later', done: 'Done', cancelled: 'Cancelled' };
function groupOf(task) {
  const mark = markOfTask(task);
  if (mark) return mark.isYours ? 'yours' : 'stuck';
  return task.state;
}
const byGroup = (list) => Object.entries(TASK_GROUPS).map(([group, name]) => [group, name, list.filter((task) => groupOf(task) === group)]).filter(([, , found]) => found.length);

// What is chosen in the list, and the task that is open. It belongs to one room.
const newTasks = () => ({ team: '', group: '', closed: null, key: null, task: null, sign: '', failure: null, busy: false });
const board = { ...newTasks(), turn: 0 };
// What belongs to another room is forgotten.
function tasksHere() {
  if (board.turn !== here.turn) Object.assign(board, newTasks(), { turn: here.turn });
  return board;
}
const openTasks = () => (state.status && state.status.tasks) || [];
const plane = () => state.status && state.status.plane;
const taskTeams = () => teams().filter(({ settings }) => settings && settings.tasks);

function openTask(key, room = here.id) {
  if (whyNotGo(room)) return;
  switchRoom(room);
  Object.assign(tasksHere(), { key, task: null, sign: '', failure: null });
  state.overlay = null;
  openView('Task');
}

// A line for a task, wherever one is listed. It opens the task.
function taskLine(task, room = here.id) {
  const { key, title, team, state: how, worker, reviewer, since } = task;
  const [glyph, name, tone] = taskState(how);
  const mark = markOfTask(task);
  const who = how === 'review' ? reviewer || worker : worker;
  const about = [key, `@${team}`, name, who && at(who), mark && mark.word].filter(Boolean).join(', ');
  return row({ key: `task ${key}`, height: null, bleed: true, name: `${oneLine(title, 100)}, ${about}` }, () => openTask(key, room),
    icon(glyph, 18, tone),
    h('span', { class: 'lines grow' }, h('span', { class: 'medium two-lines' }, oneLine(title, 100)),
      h('span', { class: 'line wraps task-about' }, faint(`${key} · ${name}`), who && agentName(at(who), { kind: 'small soft', room }),
        mark && badge(mark.glyph, mark.word, mark.isYours ? 'warn' : 'plain', mark.about))),
    faint(when(since)));
}

const MAX_HOME_TASKS = 5;
// On Home, below what waits for the Human, which has cards of its own.
function tasksPart() {
  const all = byGroup(openTasks()).flatMap(([, , list]) => list);
  if (!all.length) return null;
  return homePart('tasks', 'Tasks', button(`All ${all.length}`, () => openView('Tasks'), { look: 'bare', small: true, 'aria-label': `All ${all.length} tasks` }),
    card({ class: 'home-rows' }, all.slice(0, MAX_HOME_TASKS).map((task) => taskLine(task))));
}

const taskTitle = ({ task, wish }) => (wish === 'allow' ? `May your agents do “${oneLine(task.title, 80)}”?` : `Is “${oneLine(task.title, 80)}” finished?`);

// By what the Human is asked: the button that needs no more words, and the other.
const WISHES = {
  finish: [['accept', 'CHECK', 'Finish', 'Finished'], ['give_back', 'ARROW_BEND_UP_LEFT', 'Give back']],
  allow: [['allow', 'CHECK', 'Allow', 'Your agents may begin'], ['cancel', 'X', 'Cancel it']],
};
const isBusyTask = (key) => isPending((action) => action.kind === 'task' && action.key === key);
const whyNoAct = (key) => blocked() || (isBusyTask(key) ? 'Your answer is on its way' : null);

// Does something to a task as the Human. `said` tells afterwards what was done,
// and a sheet stays open until it worked.
function doTask(what, task, room, said, more = {}) {
  const { key } = task || {};
  const { sheet, sure = false, ...rest } = more;
  const isMove = ['to_do', 'later'].includes(what);
  act({
    kind: 'task', path: 'asks/task', room, key, said, sheet,
    body: { ask: 'act', from: 'user', act: { act: isMove ? 'move' : what, ...(key && { task: key }), ...(isMove && { to: what }), ...rest }, sure },
  });
}

// A task that only the Human can let go on.
function taskCard({ task, wish }, room) {
  const { key, team, worker } = task;
  const [[yes, sign, name, said], [no, other, refusal]] = WISHES[wish] || WISHES.finish;
  const reason = whyNoAct(key);
  return card({ key: `task ${key}`, class: 'ask-card' },
    cardTitle('CHECK_SQUARE', 'warn', taskTitle({ task, wish }), `${key} · @${team} · ${when(task.since)}`),
    note(wish === 'allow' ? 'Somebody else wrote this task in Plane. Read it first: your agents do what it says.' : 'The work is done. Look at the result, and finish it or say what is missing.'),
    worker && h('p', { class: 'line' }, faint(wish === 'allow' ? 'For' : 'Done by'), agentName(at(worker), { room })),
    h('div', { key: 'answer', class: 'line wraps' }, button('Look at it', () => openTask(key, room), { look: 'primary', blocked: whyNotGo(room) }),
      button(name, () => doTask(yes, task, room, said), { icon: sign, blocked: reason }),
      button(refusal, () => openExtra('sheet', no, task, room), { icon: other, blocked: reason })));
}

// What /tasks.js has: `list`, `task`, `plane` and `sheet`, and `leave`.
const extra = { made: null, loading: null, failure: null };
const extraReady = (made) => { extra.made = made; };

function loadExtra() {
  extra.failure = null;
  extra.loading ||= import(`/tasks.js${pageVersion()}`).catch(() => { extra.failure = OFFLINE; }).then(() => {
    extra.loading = null;
    draw();
  });
  return extra.loading;
}

function extraView(name, ...more) {
  const { made, loading: isComing, failure } = extra;
  if (made) return made[name](...more);
  if (!isComing && !failure) loadExtra();
  return failure
    ? empty('PLUGS', 'This page was not loaded', `${failure.message}. Fix: ${failure.fix}.`, line(button('Try again', loadExtra, { look: 'primary' }), button('Back', goBack)))
    : waitFor('Opening');
}

async function openExtra(name, ...more) {
  if (!extra.made) await loadExtra();
  if (extra.made) openOverlay(extra.made[name](...more));
  else addProblem('The page did not open', extra.failure);
}

// The view of the task with this key, such as SHOP-12.
const taskView = (id) => extraView('task', id);
