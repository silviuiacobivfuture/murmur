// Tasks, which are kept in Plane: a line for each of them, and the cards about them
// in the Inbox. The list, the page of one task and that of Plane are in task-list.js,
// task.js and plane.js, which are loaded once somebody opens them.

const TASK_STATES = {
  later: ['CLOCK', 'Later', 'plain'],
  to_do: ['CIRCLE_DASHED', 'To do', 'plain'],
  in_work: ['LIGHTNING', 'In work', 'agent'],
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
  asks_first: ['HAND_PALM', 'Risky: needs your yes', 'Nobody begins it before you allow it.', true],
  question: ['HAND_PALM', 'Waits for your answer', 'Nobody begins it before you answer a question about it.', true],
  asks_you: ['BELL_RINGING', 'Asks you', 'Its agent asked you something and waits for your answer.', true],
  needs_yes: ['BELL_RINGING', 'Needs your yes', 'The message with this task waits until you allow it.', true],
  error: ['WARNING', 'Stopped by an error', 'Claude stopped with an error. To go on, write to its agent.'],
  interrupted: ['WARNING', 'Interrupted', 'Its agent was interrupted. To go on, write to it.'],
  silent: ['WARNING', 'No news', 'Its agent stopped working and said nothing about this task. Ask it how far it is.'],
  agent_away: ['WIFI_SLASH', 'Agent away', 'Its agent cannot be reached now. It goes on when that is back.'],
  waits: ['CLOCK', 'Waits', 'Something else has to happen first.'],
  refused: ['WARNING', 'Refused by Plane', 'Try it again, or put this away.'],
};
// The worst that can happen if a task is done wrong, as in murmur-proto.
const RISKS = { money: 'money can be lost', private_data: 'private data can become known', access: 'the wrong people can get in', no_way_back: 'it cannot be undone' };
// Why a task asks the Human before and after the work.
const whyRisky = ({ careful, all_careful: all }) => (careful ? `This is risky work: ${RISKS[careful] || 'something can go wrong'}.` : all ? 'In this project every task asks you first.' : 'This is risky work.');
// The marks that follow from its place, beside those that it has.
function placeMarks({ marks, place = {} }) {
  const has = (...names) => marks.some(({ mark }) => names.includes(mark));
  return [place.asks_first && !has('foreign', 'rewritten') && { mark: 'asks_first', kind: whyRisky(place) }, (place.questions || []).length > 0 && !has('asks_you') && { mark: 'question' }].filter(Boolean);
}

const markName = ({ mark, yours }) => (mark === 'refused' && yours ? 'refused_you' : mark);

function readMark(found) {
  const { what, kind } = found;
  const name = markName(found);
  const [glyph, word, about, isYours] = MARKS[name];
  // What was refused comes as sentences.
  if (name.startsWith('refused')) return { name, glyph, word, about: `${unmarked(what)} ${about}`, isYours };
  if (name === 'asks_first') return { name, glyph, word, about: `${kind} ${about}`, isYours };
  return { name, glyph, word: what ? `Waits: ${plainLine(what, 80)}` : word, about: [about, what || kind].filter(Boolean).join(' '), isYours };
}
// The mark of a task that counts most, and all others that only the Human can do
// something about: none of them may hide another.
function marksOf(task) {
  const marks = [...task.marks, ...placeMarks(task)];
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
const newTasks = () => ({ project: '', part: 'way', group: '', closed: null, proposal: null, whyNot: '', key: null, task: null, sign: '', failure: null, busy: false });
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

// The page of one project: its way of work (`way`), its tasks (`list`) or its checks.
function showProject(project, part = 'way') {
  Object.assign(tasksHere(), { project, part, group: '' });
  state.overlay = null;
  if (state.view === 'Tasks') draw();
  else openView('Tasks');
}
const LEVELS = { off: 'Off', light: 'Light', normal: 'Normal', strict: 'Strict', own: 'Own choice' };
const levelName = ({ level }) => LEVELS[(level || { preset: 'light' }).preset] || 'Unknown';

// A line for a task, wherever one is listed. It opens the task.
// A day has no time zone, so it is the same on all machines.
const dayByUtc = (millis) => new Date(millis).toISOString().slice(0, 10);
const WRITTEN = 'Written, not tested';
// The state of a task in a list, with what its time says.
function timedState({ state: how, place }, word_) {
  const { due, written } = (place || {}).time || {};
  if (['done', 'cancelled'].includes(how)) return word_;
  return [written ? WRITTEN : word_, due && `${due <= now() ? 'late, ' : ''}due ${dayByUtc(due)}`, { urgent: 'urgent', high: 'high priority' }[(place || {}).priority]].filter(Boolean).join(', ');
}

function taskLine(task, room = here.id) {
  const { key, title, project, state: how, worker, reviewer, since } = task;
  const [glyph, state_, tone] = taskState(how);
  const name = timedState(task, state_);
  const mark = markOfTask(task);
  const who = how === 'review' ? reviewer || worker : worker;
  const about = [key, project, name, who && at(who), mark && mark.word].filter(Boolean).join(', ');
  return row({ key: `task ${key}`, height: null, bleed: true, name: `${plainLine(title, 100)}, ${about}` }, () => openTask(key, room),
    icon(glyph, 18, tone),
    h('span', { class: 'lines grow' }, h('span', { class: 'medium two-lines' }, plainLine(title, 100)),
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
  return section('tasks', 'Tasks', button(`All ${all.length}`, () => openView('Tasks'), { 'aria-label': `All ${all.length} tasks` }),
    block({ class: 'rows' }, all.slice(0, MAX_HOME_TASKS).map((task) => taskLine(task))));
}

const isGoal = ({ place }) => Boolean(place && place.goal);
const taskTitle = ({ task: { title, ...task }, wish }) => ({
  allow: `May your agents do “${plainLine(title, 80)}”?`,
  refused: `Plane did not take your change of “${plainLine(title, 80)}”`,
}[wish] || `Is ${isGoal(task) ? 'the goal ' : ''}“${plainLine(title, 80)}” finished?`);

// By what the Human is asked: the button that needs no more words, and the other.
const WISHES = {
  finish: [['accept', 'CHECK', 'Finish', 'Finished'], ['give_back', 'ARROW_BEND_UP_LEFT', 'Give back']],
  allow: [['allow', 'CHECK', 'Allow', 'Your agents may begin'], ['cancel', 'X', 'Cancel it']],
  refused: [['put_away', 'CHECK', 'Put it away', 'Put away'], []],
};
const wishText = (wish, task) => ({
  allow: () => (!task.marks.some(({ mark }) => ['foreign', 'rewritten'].includes(mark)) ? `${whyRisky(task.place || {})} Read it first. Your agents begin once you allow it.` : `Somebody else ${task.marks.some(({ mark }) => mark === 'rewritten') ? 'changed this task in Plane after you allowed it. Read it again' : 'wrote this task in Plane. Read it first'}: your agents do what it says.`),
  refused: () => refusalText(task),
}[wish] || (() => (isGoal(task) ? 'All of its tasks are done. Look at the whole, and finish it or say what is missing.' : `${(task.place || {}).careful ? `${whyRisky(task.place)} So only you finish it.` : 'The work is done.'} Look at the result, and finish it or say what is missing.`)))();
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
  return block({ key: `task ${key}`, class: 'ask-card' },
    cardTitle(...SIGNS[signOfTask({ task, wish })], taskTitle({ task, wish }), `${key} · ${when(task.since)}`),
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
