// One task: what it says, who works on it, what happened, and what can be done.
// It is loaded once somebody opens it, see `lateView`.

// Who may do what in which state: Human, lead, worker, reviewer or murmur, by
// their first letters. The same as `TaskAct::allowed` in murmur-proto, which a
// test compares. `to_do` and `later` move it there.
const OPEN_STATES = ['later', 'to_do', 'in_work', 'review'];
const inAll = (who, states = OPEN_STATES) => Object.fromEntries(states.map((name) => [name, who]));
const MAY = {
  edit: inAll('hl'),
  give: { to_do: 'hl' },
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
  allow: inAll('h'),
  put_away: inAll('h', [...OPEN_STATES, 'done', 'cancelled']),
};

// What the Human can press: an icon, a word, what is said afterwards, and for
// those that need words the field, its name and what becomes of it.
const TASK_ACTS = {
  allow: ['CHECK', 'Allow', 'Your agents may begin'],
  accept: ['CHECK', 'Finish', 'Finished'],
  give_back: ['ARROW_BEND_UP_LEFT', 'Give back', 'Gave back', 'missing', 'What is missing?', 'Its agent reads this and goes on with the task.'],
  give: ['PAPER_PLANE_RIGHT', 'Give to an agent', 'Gave', 'note', 'Anything to add?', 'The agent gets the task with this message.'],
  to_do: ['ARROW_UP', 'Move to To do', 'Moved to To do', 'why', 'Why?', 'The lead reads this and gives it to an agent.'],
  unclear: ['CHAT_TEXT', 'Not clear to me', 'Told the lead about', 'what', 'What is not clear?', 'The lead writes the task again in simpler words.'],
  wait: ['CLOCK', 'Say what it waits for', 'Noted for', 'what', 'What has to happen first?', 'It keeps its state, and everybody sees why it does not go on. Leave it empty once it waits for nothing.'],
  review: ['USER', 'Choose who reviews it', 'Named the reviewer of'],
  stop: ['ARROW_DOWN', 'Take it back', 'Took back', 'why', 'Why?', 'It goes back to To do, and its agent stops.'],
  later: ['CLOCK', 'Move to Later', 'Moved to Later', 'why', 'Why?', 'Nobody begins it until it is moved back.'],
  put_away: ['CHECK', 'Put it away', 'Put away', '', '', 'The task stays as it is. You only see no longer what Plane refused.'],
  cancel: ['X', 'Cancel the task', 'Cancelled', 'why', 'Why?', 'Nobody works on it any more. You can open it again.'],
};
// These may stay empty.
const OPTIONAL = ['give', 'wait'];
// The two that fit a state best. The others are behind "More".
const FIRST_ACTS = { later: ['to_do', 'accept'], to_do: ['give', 'accept'], in_work: ['accept', 'stop'], review: ['accept', 'give_back'], done: ['to_do'], cancelled: ['to_do'] };

const mayDo = (what, how, letter) => ((MAY[what] || {})[how] || '').includes(letter);
const isForeign = ({ marks }) => marks.some(({ mark }) => mark === 'foreign');

// What the Human can do with a task now, the two that fit best first.
function actsOf(task) {
  const { state: how, worker } = task;
  const refused = task.marks.filter(({ mark }) => mark === 'refused');
  // Plane never took the task itself, so nothing else can be done to it.
  if (refused.some(({ unmade }) => unmade)) return ['put_away'];
  const fitting = isForeign(task) ? ['allow', 'cancel'] : FIRST_ACTS[how] || [];
  const first = refused.some(({ yours }) => yours) ? ['put_away', ...fitting] : fitting;
  const makesSense = (what) => ({ put_away: refused.length > 0, allow: isForeign(task), give: !isForeign(task), stop: Boolean(worker) }[what] ?? true);
  return [...first, ...Object.keys(TASK_ACTS).filter((what) => !first.includes(what))].filter((what) => mayDo(what, how, 'h') && makesSense(what));
}

const isOpenAgain = (what, task) => what === 'to_do' && task && !OPEN_STATES.includes(task.state);
const actWord = (what, task) => (isOpenAgain(what, task) ? 'Open again' : TASK_ACTS[what][1]);

function startAct(what, task, room) {
  if (TASK_ACTS[what][3] || what === 'review') openOverlay(taskSheet(what, task, room));
  else doTask(what, task, room, TASK_ACTS[what][2]);
}
const taskButton = (what, task, room, look = '') => button(actWord(what, task), () => startAct(what, task, room), {
  icon: TASK_ACTS[what][0], look, blocked: whyNoAct(task.key),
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
    top(grow(word(id, 'strong'), faint(`@${task.team}`)), task.url && outside('Open in Plane', task.url)),
    column('task', WIDEST,
      h('div', { key: 'about', class: 'lines task-title' }, h('h1', { class: 'title' }, oneLine(task.title, 200)),
        h('div', { class: 'line wraps' }, badge(...taskState(task.state)), whoOf(task), !task.sent && badge('CLOCK', 'Not in Plane yet', 'warn', 'murmur sends the last change as soon as Plane answers'))),
      marksOf(task).map((mark, index) => markNotice(mark, task, index)),
      !isPhone() && taskActs(task),
      failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
      isRead && [
        read.result && taskPart('Result', h('p', { class: 'text' }, read.result)),
        taskPart('What it says', h('p', { class: 'text' }, read.text || 'Nothing more than its title.'),
          read.written_by && faint(`Plane says that ${oneLine(read.written_by, 60)} wrote it. That is not proven`)),
        read.steps.length > 0 && taskPart('What happened', h('ol', { class: 'steps happened' }, [...read.steps].reverse().map(taskStep))),
      ],
      othersPart(task)),
    isPhone() && taskActs(task),
  ];
}

const taskPart = (name, ...kids) => homePart(name, name, null, card({}, ...kids));
// A page of another server. Only what a browser can open safely is a link.
const outside = (label, url) => /^https?:\/\//.test(url) && h('a', { key: label, class: 'button', href: url, target: '_blank', rel: 'noopener noreferrer' }, label);

const whoOf = ({ worker, reviewer }) => [
  worker ? agentName(at(worker)) : faint('No agent has it yet'),
  reviewer && h('span', { class: 'line' }, faint('reviewed by'), agentName(at(reviewer))),
];

function markNotice({ name, glyph, word: title, about, isYours }, { worker }, index) {
  const [label, go] = ['asks_you', 'needs_yes'].includes(name) ? ['Answer', () => openView('Home')] : ['Write to it', () => openConversation(at(worker))];
  const isAbout = ['needs_finish', 'rewritten', 'foreign', 'waits', 'agent_away', 'refused', 'refused_you'].includes(name) || !worker;
  return h('section', { key: `mark ${index}`, class: `notice ${isYours ? 'warn' : 'plain'}`, 'aria-label': title },
    h('div', { class: 'line wraps' }, icon(glyph, 18, isYours ? 'warn' : 'plain'), h('div', { class: 'lines grow' }, h('h2', { class: 'strong' }, title.startsWith('Waits') ? 'It waits' : title), note(about)),
      !isAbout && button(label, go)));
}

function taskActs(task) {
  const [first, second, ...more] = actsOf(task);
  const menu = more.map((what) => [what, actWord(what, task), TASK_ACTS[what][5] || 'Somebody who did not work on it looks at the result.', TASK_ACTS[what][0]]);
  const toggle = () => toggleMenu({ id: 'task-more', label: 'More', options: menu, isActions: true, choose: (what) => startAct(what, task) });
  return h('div', { key: 'acts', class: 'line task-acts' }, first && taskButton(first, task, undefined, 'primary'), second && taskButton(second, task),
    more.length > 0 && button('More', toggle, { id: 'task-more', icon: 'DOTS_THREE_VERTICAL', bareIcon: true, blocked: blocked(), 'aria-haspopup': 'menu' }));
}

// Newest first. Plane does not say who did something there.
function taskStep({ at: time, by, part: role, state: how, note: said, what }, index) {
  const [glyph, name, tone] = taskState(how);
  const isPlane = !by && said === 'In Plane';
  const who = by ? agentName(at(by)) : word(isPlane ? 'Somebody in Plane' : { human: 'You', murmur: 'murmur' }[role] || 'An agent that left', 'medium');
  return h('li', { key: `${time} ${index}`, class: 'step' }, icon(glyph, 20, tone), h('div', { class: 'grow lines' },
    h('div', { class: 'line wraps' }, who, faint(`→ ${clean(what || '') || name}`), h('span', { class: 'faint', 'data-tip': exact(time) }, when(time))),
    said && !isPlane && h('p', { class: 'text soft' }, said)));
}

// What the others can do, so that nobody waits for something in vain.
const OTHERS_DO = {
  finish: 'send it to review', accept: 'finish it', give_back: 'give it back', wait: 'say what it waits for', stop: 'stop',
  give: 'give it to an agent', review: 'name who reviews it', to_do: 'move it to To do', later: 'move it to Later', edit: 'write it again',
};
function othersPart(task) {
  const { state: how, worker, reviewer, team } = task;
  const byHuman = (teamOf(`@${team}`)?.settings || {}).finisher === 'human';
  const can = (letter) => Object.keys(OTHERS_DO).filter((what) => mayDo(what, how, letter) && !(what === 'accept' && byHuman)).map((what) => OTHERS_DO[what]);
  const { lead } = state.status;
  const lines = [['w', worker], ['r', how === 'review' && reviewer], ['l', lead]].filter(([letter, who]) => who && can(letter).length);
  return lines.length > 0 && taskPart('Who else can do something', lines.map(([letter, who]) => h('p', { key: letter, class: 'line wraps' },
    agentName(at(who)), h('span', { class: 'soft' }, `can ${can(letter).join(', ').replace(/, ([^,]*)$/, ' or $1')}`))),
  byHuman && how === 'review' && note(`Only you finish the tasks of @${team}. You can change that in the team.`));
}

// Asks for what an act needs. What was typed stays until it worked.
const MIN_TITLE = 10;
const MAX_TITLE = 80;
const MAX_NOTE = 2000;
const taskSheet = (what, task, room) => ({ kind: 'task', isSheet: true, view: taskSheetView, what, task, room, text: {}, who: null, failure: null, waiting: false });

function taskSheetView(overlay) {
  const { what, task, room, text, failure, waiting } = overlay;
  const isNew = what === 'new';
  const [, , , name, label, help] = TASK_ACTS[what] || [];
  const needsAgent = ['give', 'review'].includes(what);
  const agents = needsAgent ? agentsFor(what, task) : [];
  const missing = (isNew && newTaskLacks(overlay)) || (needsAgent && !overlay.who && 'Choose an agent first')
    || (name && !OPTIONAL.includes(what) && !(text[name] || '').trim() && 'Write it first') || (waiting && 'It is on its way');
  const send = (sure) => {
    if (blocked() || (missing && !waiting)) return;
    Object.assign(overlay, { waiting: true, failure: null });
    doTask(what, task, room, isNew ? 'Created the task' : TASK_ACTS[what][2], { sheet: overlay, sure, ...(isNew ? newTaskBody(overlay) : { ...(name && { [name]: (text[name] || '').trim() }), ...(what === 'give' && { to: address(overlay.who) }), ...(what === 'review' && { by: address(overlay.who) }) }) });
  };
  overlay.submit = (isCommand) => { if (isCommand) send(false); };
  // All else is refused again, however sure one is.
  const isDoubt = failure && failure.code === 'task.alike';
  return [
    overlayTitle(isNew ? 'New task' : actWord(what, task)),
    h('div', { key: 'about', class: 'scroll ask-about' }, !isNew && h('p', { class: 'soft' }, `${task.key} · ${oneLine(task.title, 100)}`),
      isNew && newTaskFields(overlay),
      needsAgent && agentChoice(overlay, agents),
      name && longField(`task-${name}`, label, text[name], (value) => { text[name] = value; }, help, OPTIONAL.includes(what)),
      failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure))),
    h('div', { key: 'answers', class: 'line ends answers' }, button('Not now', closeOverlay),
      isDoubt && button('Do it anyway', () => send(true), { blocked: blocked() }),
      button(isNew ? 'Create the task' : actWord(what, task), () => send(false), { look: what === 'cancel' ? 'danger' : 'primary', blocked: blocked() || missing || null, tip: 'Ctrl+Enter' })),
  ];
}

const longField = (id, label, value, change, help, isOptional) => h('label', { key: id, class: 'checked' },
  h('span', { class: 'small medium' }, label, isOptional && h('span', { class: 'faint' }, ' Optional')),
  h('span', { class: 'well field long-field' }, h('textarea', { id, rows: 3, maxlength: MAX_NOTE, value: value || '', oninput: (event) => {
    change(event.target.value);
    draw();
  } })), help && h('span', { class: 'small soft' }, help));

// Members with the role that this needs. Who worked on a task never reviews it.
function agentsFor(what, { team, worker }) {
  const { settings } = teamOf(`@${team}`) || {};
  const role = what === 'give' ? 'worker' : 'reviewer';
  return ((settings && settings.members) || []).filter(({ roles }) => roles.includes(role)).map(({ agent }) => at(agent)).filter((who) => what === 'give' || !worker || who !== at(worker));
}

function agentChoice(overlay, agents) {
  if (!agents.length) return note(`No agent of @${overlay.task.team} has the role for this. Give one the role in the team first.`);
  return h('div', { key: 'agents', class: 'choices', role: 'group', 'aria-label': 'Agent' }, agents.map((who) => {
    const found = agentAt(who);
    const mark = found && agentLook(found.machine, found.agent);
    return row({ key: who, selected: overlay.who === who, name: [titleOf(who), who, mark && mark.word].filter(Boolean).join(', ') }, () => {
      overlay.who = who;
      draw();
    }, icon(overlay.who === who ? 'CHECK' : 'ROBOT', 18, overlay.who === who ? 'accent' : 'plain'), agentName(who, { full: true, grow: true }), mark && faint(mark.word));
  }));
}

const chosenTeam = ({ team }) => taskTeams().find(({ name }) => name === team) || taskTeams()[0];
function newTaskLacks({ text, project, ...overlay }) {
  const length = [...(text.title || '').trim()].length;
  if (length < MIN_TITLE || length > MAX_TITLE) return `The title needs ${MIN_TITLE} to ${MAX_TITLE} characters`;
  if (!(text.why || '').trim() || !(text.done_when || '').trim()) return 'Say why, and when it is done';
  return chosenTeam(overlay).settings.projects.length > 1 && !project ? 'Choose a project first' : null;
}

function newTaskFields(overlay) {
  const { text } = overlay;
  const team = chosenTeam(overlay);
  const { projects } = team.settings;
  const set = (name) => (value) => { text[name] = value; };
  const pick = (id, label, options, current, choose) => options.length > 1 && h('div', { key: id, class: 'line wraps' }, word(label, 'small medium'), menuButton(id, `${label}: ${current}`, current, options, null, (value) => {
    choose(value);
    draw();
  }));
  const project = projects.find(({ id }) => id === overlay.project);
  return [
    checkedField('task-title', 'What should somebody be able to do then?', text.title || '', set('title'), { help: `Everyday words, ${MIN_TITLE} to ${MAX_TITLE} characters. Such as: Customers can pay by card.`, maxlength: 200 }),
    longField('task-why', 'Why?', text.why, set('why')),
    longField('task-done', 'How can anybody tell that it is done?', text.done_when, set('done_when')),
    longField('task-not', 'What is not part of it?', text.not, set('not'), null, true),
    pick('task-team', 'Team', taskTeams().map(({ name }) => [name, `@${name}`, '']), `@${team.name}`, (name) => Object.assign(overlay, { team: name, project: null })),
    pick('task-project', 'Project', projects.map(({ id, name, key }) => [id, name, key]), project ? project.name : 'Choose', (id) => { overlay.project = id; }),
    note('Everybody in the project can read it in Plane. Leave out passwords and private things.'),
  ];
}

function newTaskBody({ text, project, ...overlay }) {
  const said = (name) => (text[name] || '').trim();
  return { team: chosenTeam(overlay).name, project: project || null, draft: { title: said('title'), why: said('why'), done_when: said('done_when'), not: said('not') }, module: null, later: false };
}

OVERLAY_FOCUS.task = ({ what }) => (what === 'new' ? 'task-title' : TASK_ACTS[what][3] && what !== 'give' ? `task-${TASK_ACTS[what][3]}` : null);
extra.made = { list: tasksView, task: oneTask, sheet: taskSheet, plane: planeView, leave: leavePlane };
