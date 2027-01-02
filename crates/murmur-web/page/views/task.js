// One task: what it says, who works on it, what happened, and what can be done.
// It is loaded once somebody opens it, see `lateView`.

// Who may do what in which state: Human, lead, worker, reviewer or murmur, by
// their first letters. The same as `TaskAct::allowed` in murmur-proto, which a
// test compares. `to_do` and `later` move it there.
const OPEN_STATES = ['later', 'to_do', 'in_work', 'review'];
const inAll = (who, states = OPEN_STATES) => Object.fromEntries(states.map((name) => [name, who]));
const MAY = {
  edit: inAll('hl'),
  give: { to_do: 'hlw' },
  begin: { to_do: 'm' },
  finish: { in_work: 'hw' },
  give_back: { review: 'hr' },
  accept: { ...inAll('h'), review: 'hr' },
  wait: { to_do: 'hlw', in_work: 'hlw', review: 'hlr' },
  stop: { to_do: 'hlwm', in_work: 'hlwm' },
  review: { in_work: 'hl', review: 'hl' },
  to_do: inAll('hl', ['later', 'done', 'cancelled']),
  later: { to_do: 'hl' },
  cancel: inAll('hl'),
  unclear: inAll('h'),
  comment: inAll('hlwr'),
  allow: inAll('h'),
  put_away: inAll('h', [...OPEN_STATES, 'done', 'cancelled']),
};

// What the Human can press: an icon, a word, what is said afterwards, and for
// those that need words the field, its name and what becomes of it.
const TASK_ACTS = {
  allow: ['CHECK', 'Allow', 'Your agents may begin', '', '', 'Your agents may begin it then.'],
  accept: ['CHECK', 'Finish', 'Finished', '', '', 'It is done then. You can open it again.'],
  give_back: ['ARROW_BEND_UP_LEFT', 'Give back', 'Gave back', 'missing', 'What is missing?', 'Its agent reads this and goes on with the task.'],
  give: ['PAPER_PLANE_RIGHT', 'Give to an agent', 'Gave', 'note', 'Anything to add?', 'The agent gets the task with this message.'],
  to_do: ['ARROW_UP', 'Move to To do', 'Moved to To do', 'why', 'Why?', 'The lead reads this and gives it to an agent.'],
  unclear: ['CHAT_TEXT', 'Not clear to me', 'Told the lead about', 'what', 'What is not clear?', 'The lead writes the task again in simpler words.'],
  wait: ['CLOCK', 'Say what it waits for', 'Noted for', 'what', 'What has to happen first?', 'It keeps its state, and everybody sees why it does not go on. Leave it empty once it waits for nothing.'],
  comment: ['CHAT_TEXT', 'Write a comment', 'Wrote about', 'text', 'What should everybody know?', 'It stands with the task, and changes nothing else.'],
  review: ['USER', 'Choose who reviews it', 'Named the reviewer of'],
  finish: ['CHECKS', 'Send to review', 'Sent to review', 'result', 'What is possible now?', 'Somebody who did not work on it tries this.'],
  stop: ['ARROW_DOWN', 'Take it back', 'Took back', 'why', 'Why?', 'It goes back to To do, and its agent stops.'],
  later: ['CLOCK', 'Move to Later', 'Moved to Later', 'why', 'Why?', 'Nobody begins it until you move it back.'],
  put_away: ['CHECK', 'Put it away', 'Put away', '', '', 'The task stays as it is. murmur only hides what Plane refused.'],
  cancel: ['X', 'Cancel the task', 'Cancelled', 'why', 'Why?', 'Nobody works on it any more. You can open it again.'],
};
// These may stay empty.
const OPTIONAL = ['give', 'wait'];
// The two that fit a state best. The others are behind "More".
const FIRST_ACTS = { later: ['to_do', 'accept'], to_do: ['give', 'accept'], in_work: ['accept', 'stop'], review: ['accept', 'give_back'], done: ['to_do'], cancelled: ['to_do'] };

const mayDo = (what, how, letter) => ((MAY[what] || {})[how] || '').includes(letter);
// Somebody else wrote it, or it is risky.
const isAsked = ({ marks, place = {} }) => Boolean(place.asks_first) || marks.some(({ mark }) => mark === 'foreign');
// Nobody works on a goal itself.
const GOAL_ACTS = ['accept', 'cancel', 'comment', 'unclear', 'put_away', 'allow'];

// What the Human can do with a task now, the two that fit best first.
function actsOf(task) {
  const { state: how, worker } = task;
  const refused = task.marks.filter(({ mark }) => mark === 'refused');
  // Plane never took the task itself, so nothing else can be done to it.
  if (refused.some(({ unmade }) => unmade)) return ['put_away'];
  const fitting = isGoal(task) && OPEN_STATES.includes(how) ? (task.marks.some(({ mark }) => mark === 'needs_finish') ? ['accept', 'cancel'] : ['cancel']) : isAsked(task) ? ['allow', 'cancel'] : FIRST_ACTS[how] || [];
  const first = refused.some(({ yours }) => yours) ? ['put_away', ...fitting] : fitting;
  const makesSense = (what) => ({ put_away: refused.length > 0, allow: isAsked(task), give: !isAsked(task), stop: Boolean(worker) }[what] ?? true) && (!isGoal(task) || !OPEN_STATES.includes(how) || GOAL_ACTS.includes(what));
  return [...first, ...Object.keys(TASK_ACTS).filter((what) => !first.includes(what))].filter((what) => mayDo(what, how, 'h') && makesSense(what));
}

const isOpenAgain = (what, task) => what === 'to_do' && task && !OPEN_STATES.includes(task.state);
const GOAL_WORDS = { accept: 'Finish the goal', cancel: 'Stop the goal' };
const actWord = (what, task) => (isOpenAgain(what, task) ? 'Open again' : (task && isGoal(task) && GOAL_WORDS[what]) || TASK_ACTS[what][1]);

function startAct(what, task, room) {
  if (TASK_ACTS[what][3] || what === 'review') openOverlay(taskSheet(what, task, room));
  else doTask(what, task, room, TASK_ACTS[what][2]);
}
const notReady = ({ place = {} }) => (place.not_ready ? `Not yet: ${place.not_ready}` : null);
const taskButton = (what, task, room, look = '') => button(actWord(what, task), () => startAct(what, task, room), {
  icon: TASK_ACTS[what][0], look, blocked: whyNoAct(task.key) || (what === 'give' ? notReady(task) : null),
});

// Reads the task again whenever something about it changed.
async function loadTask(key, sign) {
  const { turn } = here;
  Object.assign(board, { busy: true, sign });
  let found;
  try {
    found = { task: await call('asks/task', { ask: 'show', task: key }), failure: null };
  } catch (failure) {
    found = { failure };
  }
  if (turn !== here.turn) return;
  board.busy = false;
  if (board.key === key) {
    Object.assign(board, found);
    // Plane gave it another name since.
    if (found.task) board.key = found.task.key;
  }
  draw();
}

function oneTask(id = board.key) {
  const known = openTasks().find(({ key }) => key === id);
  const { task: read, failure, busy, sign } = tasksHere();
  const isRead = read && read.key === id;
  const wanted = JSON.stringify([id, known]);
  if (id && isOnline() && !busy && (sign !== wanted)) loadTask(id, wanted);
  // A yes is for the text that is shown, also if a newer one could not be read yet.
  const task = isRead || known ? { ...(isRead && read), ...known, ...(isRead && { seen: read.seen }) } : null;
  const top = (...kids) => h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack, { tip: 'Back (Esc)' }), ...kids);
  if (!task) return [top(grow(h('h1', { class: 'cut title' }, id || 'Task'))), failure ? h('div', { key: 'failure', class: 'notice bad', role: 'alert' }, failureLines(failure)) : waitFor('Loading the task')];
  return [
    top(grow(word(id, 'strong'), faint(task.project)), task.url && outside('Open in Plane', task.url)),
    column('task', WIDEST,
      h('div', { key: 'about', class: 'lines task-title' }, h('h1', { class: 'title' }, plainLine(task.title, 200)),
        h('div', { class: 'line wraps' }, badge(...taskState(task.state)), isRead && roundOf(read), !task.sent && badge('CLOCK', 'Not in Plane yet', 'warn', 'murmur sends the last change as soon as Plane answers')),
        (task.place || {}).part_of && h('p', { key: 'goal', class: 'line wraps' }, faint('Part of'), button(`the goal ${task.place.part_of}`, () => openTask(task.place.part_of))),
        timeBadges(task),
        !isGoal(task) && whoOf(task)),
      !isGoal(task) && wayOf(isRead ? { ...task, steps: read.steps } : task),
      marksOf(task).map((mark, index) => markNotice(mark, task, index)),
      heldBack(task),
      timePart(task),
      OPEN_STATES.includes(task.state) && latePart(flowScript, 'gates', task),
      isGoal(task) && latePart(flowScript, 'goal', task),
      !isPhone() && taskActs(task),
      failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
      isRead && [
        read.result && taskPart('Result', h('p', { class: 'text' }, unmarked(read.result))),
        proofPart(read), answersPart(read),
        taskPart('What it says', h('p', { class: 'text' }, unmarked(read.text || 'Nothing more than its title.')),
          read.written_by && faint(`Plane says that ${oneLine(read.written_by, 60)} wrote it. That is not proven`)),
        read.steps.length > 0 && taskPart('What happened', h('ol', { class: 'steps happened' }, [...read.steps].reverse().map(taskStep))),
      ],
      // Below what is read, and not in its place before.
      (isRead || failure) && othersPart(task)),
    isPhone() && taskActs(task),
  ];
}

const taskPart = (name, ...kids) => section(name, name, null, block({}, ...kids));

const whoOf = ({ worker, reviewer }) => [['Worker', worker], ['Reviewer', reviewer]].map(([part, who]) => h('p', { key: part, class: 'line wraps' },
  faint(part), who ? agentName(at(who), { full: true }) : faint('Nobody yet')));

// As in murmur-proto: how often a task can be given back.
const ROUNDS = 3;
const roundOf = ({ rounds = 0 }) => rounds > 0 && badge('ARROW_BEND_UP_LEFT', `Round ${rounds + 1}`, 'plain', `Given back ${plural(rounds, 'time', 'times')}. After ${ROUNDS} times only you can finish it.`);

function markNotice({ name, glyph, word: title, about, isYours }, { worker }, index) {
  const [label, go] = ['asks_you', 'needs_yes'].includes(name) ? ['Answer', () => openView('Home')] : ['Write to it', () => openConversation(at(worker))];
  if (name === 'question') return h('section', { key: `mark ${index}`, class: 'notice warn', 'aria-label': title }, h('div', { class: 'line wraps' }, icon(glyph, 18, 'warn'), h('div', { class: 'lines grow' }, h('h2', { class: 'strong' }, title), note(about))));
  const isAbout = ['needs_finish', 'asks_first', 'rewritten', 'foreign', 'waits', 'agent_away', 'refused', 'refused_you'].includes(name) || !worker;
  return h('section', { key: `mark ${index}`, class: `notice ${isYours ? 'warn' : 'plain'}`, 'aria-label': title },
    h('div', { class: 'line wraps' }, icon(glyph, 18, isYours ? 'warn' : 'plain'), h('div', { class: 'lines grow' }, h('h2', { class: 'strong' }, title.startsWith('Waits') ? 'It waits' : title), note(about)),
      !isAbout && button(label, go)));
}

function taskActs(task) {
  const all = actsOf(task);
  // Somebody has to say something first, so nothing else is offered as the way on.
  const isAsked_ = ((task.place || {}).questions || []).length > 0;
  const [first, second, ...more] = isAsked_ ? [null, null, ...all] : isGoal(task) && all[0] === 'cancel' ? [null, ...all] : all;
  const writes = OPEN_STATES.includes(task.state) && !task.marks.some(({ unmade }) => unmade) ? Object.entries(TASK_WRITES) : [];
  const menu = [...writes.map(([what, [glyph, name, about]]) => [what, name, about, glyph]), ...more.map((what) => [what, actWord(what, task), TASK_ACTS[what][5] || 'Somebody who did not work on it looks at the result.', TASK_ACTS[what][0], what === 'give' ? notReady(task) : null])];
  const toggle = () => toggleMenu({ id: 'task-more', label: 'More', options: menu, isActions: true, choose: (what) => (TASK_WRITES[what] ? openOverlay(taskSheet(what, task)) : startAct(what, task)) });
  return h('div', { key: 'acts', class: 'line task-acts' }, isAsked_ && button('Answer', () => openView('Home'), { look: 'primary' }), first && taskButton(first, task, undefined, 'primary'), second && taskButton(second, task),
    menu.length > 0 && button('More', toggle, { id: 'task-more', icon: 'DOTS_THREE_VERTICAL', bareIcon: true, blocked: blocked(), 'aria-haspopup': 'menu' }));
}

// Newest first. Plane does not say who did something there.
function taskStep({ at: time, by, part: role, state: how, note: said, what }, index) {
  const [glyph, name, tone] = taskState(how);
  const isPlane = !by && said === 'In Plane';
  const who = by ? agentName(at(by)) : word(isPlane ? 'Somebody in Plane' : { human: 'You', murmur: 'murmur' }[role] || 'An agent that left', 'medium');
  return h('li', { key: `${time} ${index}`, class: 'step' }, icon(glyph, 20, tone), h('div', { class: 'grow lines' },
    h('div', { class: 'line wraps' }, who, faint(`→ ${unmarked(what || '') || name}`), h('span', { class: 'faint', 'data-tip': exact(time) }, when(time))),
    said && !isPlane && h('p', { class: 'text soft' }, unmarked(said))));
}

// What the others can do, so that nobody waits for something in vain.
const OTHERS_DO = {
  finish: 'send it to review', accept: 'finish it', give_back: 'give it back', wait: 'say what it waits for', stop: 'stop',
  give: 'give it to an agent', review: 'name who reviews it', to_do: 'move it to To do', later: 'move it to Later', edit: 'write it again',
};
function othersPart(task) {
  const { state: how, worker, reviewer } = task;
  const byHuman = roomNow().finisher === 'human';
  const can = (letter) => Object.keys(OTHERS_DO).filter((what) => mayDo(what, how, letter) && !(what === 'accept' && byHuman)).map((what) => OTHERS_DO[what]);
  const { lead } = state.status;
  const lines = [['w', worker], ['r', how === 'review' && reviewer], ['l', lead]].filter(([letter, who]) => who && can(letter).length);
  return lines.length > 0 && taskPart('Who else can do something', lines.map(([letter, who]) => h('p', { key: letter, class: 'line wraps' },
    agentName(at(who)), h('span', { class: 'soft' }, `can ${can(letter).join(', ').replace(/, ([^,]*)$/, ' or $1')}`))),
  byHuman && how === 'review' && note('Only you finish the tasks of this room. You can change that on its page.'));
}

OVERLAY_FOCUS.task = ({ what }) => (['new', 'edit'].includes(what) ? 'task-title' : what === 'plan' ? null : TASK_ACTS[what][3] && what !== 'give' ? `task-${TASK_ACTS[what][3]}` : null);
extra.made = { act: startAct, list: tasksView, task: oneTask, sheet: taskSheet };
