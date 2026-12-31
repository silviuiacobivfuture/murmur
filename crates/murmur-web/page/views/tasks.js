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
  refused_you: ['WARNING', 'Refused by Plane', 'Try it again, or put this away.', true],
  rewritten: ['BELL_RINGING', 'Changed after your yes', 'Somebody else changed this in Plane after you allowed it. No agent goes on with it before you allow it again.', true],
  needs_finish: ['BELL_RINGING', 'Ready for you', 'The work is done. Only you can finish it now.', true],
  foreign: ['BELL_RINGING', 'Written by somebody else', 'Somebody else wrote this in Plane. No agent begins it before you allow it.', true],
  asks_you: ['BELL_RINGING', 'Asks you', 'Its agent asked you something and waits for your answer.', true],
  needs_yes: ['BELL_RINGING', 'Needs your yes', 'The message with this task waits until you allow it.', true],
  error: ['WARNING', 'Stopped by an error', 'Claude stopped with an error. To go on, write to its agent.'],
  interrupted: ['WARNING', 'Interrupted', 'Its agent was interrupted. To go on, write to it.'],
  silent: ['WARNING', 'No news', 'Its agent stopped working and said nothing about this task. Ask it how far it is.'],
  agent_away: ['WIFI_SLASH', 'Agent away', 'Its agent cannot be reached now. It goes on when that is back.'],
  waits: ['CLOCK', 'Waits', 'Something else has to happen first.'],
  refused: ['WARNING', 'Refused by Plane', 'Try it again, or put this away.'],
};
const markName = ({ mark, yours }) => (mark === 'refused' && yours ? 'refused_you' : mark);

function readMark(found) {
  const { what, kind } = found;
  const name = markName(found);
  const [glyph, word, about, isYours] = MARKS[name];
  // What was refused comes as sentences.
  if (name.startsWith('refused')) return { name, glyph, word, about: `${clean(what)} ${about}`, isYours };
  return { name, glyph, word: what ? `Waits: ${oneLine(what, 80)}` : word, about: [about, what || kind].filter(Boolean).join(' '), isYours };
}
// The mark of a task that counts most, and all others that only the Human can do
// something about: none of them may hide another.
function marksOf({ marks }) {
  const isRewritten = marks.some(({ mark }) => mark === 'rewritten');
  // Whoever changed it is somebody else as well.
  const left = marks.filter(({ mark }) => !(isRewritten && mark === 'foreign'));
  const all = Object.keys(MARKS).flatMap((name) => left.filter((mark) => markName(mark) === name)).map(readMark);
  return all.filter(({ isYours }, index) => !index || isYours);
}
const markOfTask = (task) => marksOf(task)[0] || null;
// What the card about a refusal says. Something else may wait behind it.
function refusalText(task) {
  const [first, ...more] = marksOf(task);
  return [first && first.about, ...more.filter(({ name }) => !name.startsWith('refused')).map(({ word }) => `It also needs you: ${word}.`)].filter(Boolean).join(' ');
}

const TASK_GROUPS = { yours: 'Needs you', stuck: 'Does not go on', review: 'Review', in_work: 'In work', to_do: 'To do', later: 'Later', done: 'Done', cancelled: 'Cancelled' };
function groupOf(task) {
  const mark = markOfTask(task);
  if (mark) return mark.isYours ? 'yours' : 'stuck';
  return task.state;
}
const byGroup = (list) => Object.entries(TASK_GROUPS).map(([group, name]) => [group, name, list.filter((task) => groupOf(task) === group)]).filter(([, , found]) => found.length);

// What is chosen in the list, and the task that is open. It belongs to one room.
const newTasks = () => ({ project: '', group: '', closed: null, key: null, task: null, sign: '', failure: null, busy: false });
const board = { ...newTasks(), turn: 0 };
// What belongs to another room is forgotten.
function tasksHere() {
  if (board.turn !== here.turn) Object.assign(board, newTasks(), { turn: here.turn });
  return board;
}
const openTasks = () => (state.status && state.status.tasks) || [];
const plane = () => state.status && state.status.plane;
// Those that the agents of the room work in, if tasks are on.
const taskProjects = () => (roomNow().tasks ? roomNow().projects : []);
const planePage = (address, path) => `${address.replace('//api.plane.so', '//app.plane.so')}/${path}`;
// A page of another server. Only what a browser can open safely is a link.
const outside = (label, url) => /^https?:\/\//.test(url) && h('a', { key: label, class: 'button', href: url, target: '_blank', rel: 'noopener noreferrer' }, label);

function openTask(key, room = here.id) {
  if (whyNotGo(room)) return;
  switchRoom(room);
  Object.assign(tasksHere(), { key, task: null, sign: '', failure: null });
  state.overlay = null;
  openView('Task');
}

// A line for a task, wherever one is listed. It opens the task.
function taskLine(task, room = here.id) {
  const { key, title, project, state: how, worker, reviewer, since } = task;
  const [glyph, name, tone] = taskState(how);
  const mark = markOfTask(task);
  const who = how === 'review' ? reviewer || worker : worker;
  const about = [key, project, name, who && at(who), mark && mark.word].filter(Boolean).join(', ');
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
  // Those that do not go on are above, see `needsLook`.
  const all = byGroup(openTasks()).filter(([group]) => group !== 'stuck').flatMap(([, , list]) => list);
  if (!all.length) return null;
  return homePart('tasks', 'Tasks', button(`All ${all.length}`, () => openView('Tasks'), { look: 'bare', small: true, 'aria-label': `All ${all.length} tasks` }),
    card({ class: 'home-rows' }, all.slice(0, MAX_HOME_TASKS).map((task) => taskLine(task))));
}

const taskTitle = ({ task: { title }, wish }) => ({
  allow: `May your agents do “${oneLine(title, 80)}”?`,
  refused: `Plane did not take your change of “${oneLine(title, 80)}”`,
}[wish] || `Is “${oneLine(title, 80)}” finished?`);

// By what the Human is asked: the button that needs no more words, and the other.
const WISHES = {
  finish: [['accept', 'CHECK', 'Finish', 'Finished'], ['give_back', 'ARROW_BEND_UP_LEFT', 'Give back']],
  allow: [['allow', 'CHECK', 'Allow', 'Your agents may begin'], ['cancel', 'X', 'Cancel it']],
  refused: [['put_away', 'CHECK', 'Put it away', 'Put away'], []],
};
const wishText = (wish, task) => ({
  allow: () => `Somebody else ${task.marks.some(({ mark }) => mark === 'rewritten') ? 'changed this task in Plane after you allowed it. Read it again' : 'wrote this task in Plane. Read it first'}: your agents do what it says.`,
  refused: () => refusalText(task),
}[wish] || (() => 'The work is done. Look at the result, and finish it or say what is missing.'))();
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
    body: { ask: 'act', from: 'user', act: { act: isMove ? 'move' : what, ...(key && { task: key }), ...(isMove && { to: what }), ...(what === 'allow' && { text: task.seen }), ...rest }, sure },
  });
}

// A task that only the Human can let go on.
function taskCard({ task, wish }, room) {
  const { key, worker } = task;
  const [[yes, sign, name, said], [no, other, refusal]] = WISHES[wish] || WISHES.finish;
  const reason = whyNoAct(key);
  return card({ key: `task ${key}`, class: 'ask-card' },
    cardTitle('CHECK_SQUARE', 'warn', taskTitle({ task, wish }), `${key} · ${when(task.since)}`),
    note(wishText(wish, task)),
    worker && h('p', { class: 'line' }, faint({ allow: 'For', refused: 'Its agent is' }[wish] || 'Done by'), agentName(at(worker), { room })),
    h('div', { key: 'answer', class: 'line wraps' }, button('Look at it', () => openTask(key, room), { look: 'primary', blocked: whyNotGo(room) }),
      button(name, () => doTask(yes, task, room, said), { icon: sign, blocked: reason }),
      no && button(refusal, () => openExtra('sheet', no, task, room), { icon: other, blocked: reason })));
}

// Opens a dialog of /tasks.js.
const openExtra = (name, ...more) => withScript(extra, (made) => openOverlay(made[name](...more)));

// The view of the task with this key, such as SHOP-12.
const taskView = (id) => lateView(extra, 'task', id);
