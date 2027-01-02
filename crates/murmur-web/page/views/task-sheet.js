// Asks for what an act needs. What was typed stays until it worked.
const MIN_TITLE = 10;
const MAX_TITLE = 80;
const MAX_NOTE = 2000;
const taskSheet = (what, task, room, project = null) => {
  const { place = {} } = task || {};
  return { kind: 'task', isSheet: true, view: taskSheetView, what, task, room, project, text: what === 'edit' ? readText(task) : {}, who: null, next: '', plan: { goal: false, part_of: place.part_of || null, after: place.after || [], risk: place.careful || null, priority: place.priority || 'none', ...typedTimes(place.time) }, failure: null, waiting: false };
};

// The parts of the text of a task, as murmur writes it (`task_text` in murmur-engine).
// What somebody wrote in Plane in another way all goes to the first field.
function readText({ title, text = '' }) {
  const [rest, not = ''] = text.split(/\n*^Not part of it: /m);
  const [why, done = ''] = rest.split(/\n*^Done when: /m);
  return { title, why: why.replace(/^Why: /, '').trim(), done_when: done.trim(), not: not.trim() };
}

function taskSheetView(overlay) {
  const { what, task, room, text, failure, waiting } = overlay;
  const isNew = what === 'new';
  const isEdit = what === 'edit';
  const [, , , name, label, help] = TASK_ACTS[what] || [];
  const title = isNew ? 'New task' : TASK_WRITES[what] ? TASK_WRITES[what][1] : actWord(what, task);
  const yes = isNew ? (overlay.plan.goal ? 'Create the goal' : 'Create the task') : TASK_WRITES[what] ? 'Save' : actWord(what, task);
  const needsAgent = ['give', 'review'].includes(what);
  const agents = needsAgent ? agentsFor(what, task) : [];
  const missing = ((isNew || what === 'plan') && timesLack(overlay.plan)) || ((isNew || isEdit) && newTaskLacks(overlay, isNew)) || (needsAgent && !overlay.who && 'Choose an agent first')
    || (name && !OPTIONAL.includes(what) && !(text[name] || '').trim() && 'Write it first') || (what === 'finish' && !(text.checked || '').trim() && 'Say how you checked it') || (waiting && 'It is on its way');
  const send = (sure) => {
    if (blocked() || (missing && !waiting)) return;
    Object.assign(overlay, { waiting: true, failure: null });
    if (what === 'plan' || (isNew && hasPlan(overlay.plan))) {
      planTask(overlay, sure);
      return;
    }
    if (isEdit) {
      doTask('edit', task, room, 'Changed', { sheet: overlay, sure, draft: draftOf(text) });
      return;
    }
    doTask(what, task, room, isNew ? 'Created the task' : TASK_ACTS[what][2], { sheet: overlay, sure, ...(isNew ? { ...newTaskBody(overlay), after: thenGive(overlay) } : { ...(name && { [name]: (text[name] || '').trim() }), ...(what === 'finish' && { checked: text.checked.trim() }), ...(what === 'give' && { to: address(overlay.who) }), ...(what === 'review' && { by: address(overlay.who) }) }) });
  };
  overlay.submit = (isCommand) => { if (isCommand) send(false); };
  // All else is refused again, however sure one is.
  const isDoubt = failure && failure.code === 'task.alike';
  return [
    overlayTitle(title),
    h('div', { key: 'about', class: 'scroll ask-about' }, !isNew && h('p', { class: 'soft' }, `${task.key} · ${plainLine(task.title, 100)}`),
      isNew && newTaskFields(overlay),
      isEdit && [...textFields(overlay), (task.place || {}).careful && note('It is risky work, so you are asked again when the text changes.')],
      what === 'plan' && planFields(overlay, task),
      what === 'cancel' && isGoal(task) && note('Its open tasks stop too. What is done stays done.'),
      needsAgent && agentChoice(overlay, agents),
      name && longField(`task-${name}`, label, text[name], (value) => { text[name] = value; }, help, OPTIONAL.includes(what)),
      what === 'finish' && longField('task-checked', 'How was that checked?', text.checked, (value) => { text.checked = value; }, 'Such as: I paid an order with a test card.'),
      failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure))),
    h('div', { key: 'answers', class: 'line ends answers' }, button('Not now', closeOverlay),
      isDoubt && button('Do it anyway', () => send(true), { blocked: blocked() }),
      button(yes, () => send(false), { look: what === 'cancel' ? 'danger' : 'primary', blocked: blocked() || missing || null, tip: 'Ctrl+Enter' })),
  ];
}

const longField = (id, label, value, change, help, isOptional) => h('label', { key: id, class: 'checked' },
  h('span', { class: 'small medium' }, label, isOptional && h('span', { class: 'faint' }, ' Optional')),
  h('span', { class: 'well field long-field' }, h('textarea', { id, rows: 3, maxlength: MAX_NOTE, value: value || '', oninput: (event) => {
    change(event.target.value);
    draw();
  } })), help && h('span', { class: 'small soft' }, help));

// Agents of the project with the role that this needs, and to review also the
// lead. Who worked on a task never reviews it.
function agentsFor(what, { project, worker }) {
  const role = what === 'give' ? 'worker' : 'reviewer';
  const fitting = roomNow().agents.filter((one) => one.project === project && one.roles.includes(role)).map(({ agent }) => at(agent));
  const { lead } = state.status;
  const all = what === 'review' && lead ? [...new Set([...fitting, at(lead)])] : fitting;
  return all.filter((who) => what === 'give' || !worker || who !== at(worker));
}

function agentChoice(overlay, agents) {
  const { task: { project }, what } = overlay;
  if (!agents.length) {
    return [note(`No agent of ${project} is a ${what === 'give' ? 'worker' : 'reviewer'} yet. Open an agent and give it that role.`),
      line(button('Show the agents', () => { closeOverlay(); openPart('agents'); }, { icon: 'ROBOT' }))];
  }
  return h('div', { key: 'agents', class: 'choices', role: 'group', 'aria-label': 'Agent' }, agents.map((who) => {
    const found = agentAt(who);
    const mark = found && agentLook(found.machine, found.agent);
    return row({ key: who, selected: overlay.who === who, name: [titleOf(who), who, mark && mark.word].filter(Boolean).join(', ') }, () => {
      overlay.who = who;
      draw();
    }, icon(overlay.who === who ? 'CHECK' : 'ROBOT', 18, overlay.who === who ? 'accent' : 'plain'), agentName(who, { full: true, grow: true }), mark && faint(mark.word));
  }));
}

// With only one there is nothing to choose.
const projectFor = ({ project }) => (taskProjects().length === 1 ? taskProjects()[0] : taskProjects().find(({ id }) => id === project));
function newTaskLacks({ text, project }, isNew = true) {
  const length = [...(text.title || '').trim()].length;
  if (length < MIN_TITLE || length > MAX_TITLE) return `The title needs ${MIN_TITLE} to ${MAX_TITLE} characters`;
  if (!(text.why || '').trim() || !(text.done_when || '').trim()) return 'Say why, and when it is done';
  return !isNew || projectFor({ project }) ? null : 'Choose a project first';
}

function textFields({ text }) {
  const set = (name) => (value) => { text[name] = value; };
  return [
    checkedField('task-title', 'What should somebody be able to do then?', text.title || '', set('title'), { help: `Everyday words, ${MIN_TITLE} to ${MAX_TITLE} characters. Such as: Customers can pay by card.`, maxlength: 200 }),
    longField('task-why', 'Why?', text.why, set('why')),
    longField('task-done', 'How can anybody tell that it is done?', text.done_when, set('done_when'), 'One line for each point, if there are several. The reviewer tries each of them.'),
    longField('task-not', 'What is not part of it?', text.not, set('not'), null, true),
  ];
}

function newTaskFields(overlay) {
  const project = projectFor(overlay);
  const options = taskProjects().map(({ id, key, name }) => [id, key, oneLine(name, 80)]);
  return [
    ...textFields(overlay),
    h('div', { key: 'project', class: 'line wraps' }, word('Project', 'small medium'), menuButton('task-project', `Project: ${project ? project.key : 'Choose'}`, project ? project.key : 'Choose', options, project && project.id, (id) => {
      overlay.project = id;
      draw();
    })),
    project && whoFields(overlay, project),
    planFields(overlay, null),
    note('Everybody in the project can read it in Plane. Leave out passwords and private things.'),
  ];
}

// Who does a new task: '' for the lead, 'later', or an agent. Nobody works on a goal.
const nextOf = ({ next, plan }) => (plan.goal ? '' : next);
const getsIt = (overlay) => (['', 'later'].includes(nextOf(overlay)) ? null : overlay.next);
function whoFields(overlay, { key }) {
  if (overlay.plan.goal) return null;
  const workers = agentsFor('give', { project: key });
  // An agent of the project that was chosen before.
  if (getsIt(overlay) && !workers.includes(overlay.next)) overlay.next = '';
  const busy = (who) => openTasks().find(({ state: now, worker }) => now === 'in_work' && worker && at(worker) === who);
  const options = [
    state.status.lead ? ['', 'The lead decides', 'It gives the task to an agent.'] : ['', 'Nobody yet', 'This room has no lead. Give it to an agent later.'],
    ['later', 'Nobody yet, keep it in Later', 'You move it to To do later.'],
    ...workers.map((who) => [who, titleOf(who) || who, busy(who) ? `It works on ${busy(who).key}. It gets this next.` : 'It gets the task at once.']),
  ];
  const [, now] = options.find(([id]) => id === overlay.next);
  return h('div', { key: 'who', class: 'lines' }, h('div', { class: 'line wraps' }, word('Who does it?', 'small medium'), menuButton('task-who', `Who does it? ${now}`, now, options, overlay.next, (next) => {
    overlay.next = next;
    draw();
  })), !workers.length && note(`No agent of ${key} is a worker yet. Open an agent and give it that role.`));
}

// The second half of a new task. One message says both, once the agent has it.
function thenGive(overlay) {
  const to = getsIt(overlay);
  const { room } = overlay;
  return to && ((reply) => act({
    kind: 'task-give', path: 'asks/task', room, key: reply.key, to,
    body: { ask: 'act', from: 'user', act: { act: 'give', task: reply.key, to: address(to), note: '' }, sure: false },
  }));
}

function draftOf(text) {
  const said = (name) => (text[name] || '').trim();
  return { title: said('title'), why: said('why'), done_when: said('done_when'), not: said('not') };
}
const newTaskBody = ({ text, project, next, plan }) => ({ project: projectFor({ project }).id, draft: draftOf(text), module: null, later: nextOf({ next, plan }) === 'later' });

const hasPlan = ({ goal, part_of: part, after, risk, priority, due, expect }) => goal || priority !== 'none' || Boolean(part) || after.length > 0 || Boolean(risk) || Boolean(due.trim()) || Boolean(expect.trim());

// Its place among the others goes together with it, so that it happens as a whole.
function planTask(overlay, sure) {
  const { task, room, plan } = overlay;
  const isNew = !task;
  const { place: before = {} } = task || {};
  const said = { ...(plan.goal && { goal: true }), ...(plan.part_of && { part_of: plan.part_of }), ...((plan.after.length > 0 || (before.after || []).length > 0) && { after: plan.after }), ...((plan.risk || before.careful) && { risk: plan.risk || 'nothing' }), ...(plan.priority !== (before.priority || 'none') && { priority: plan.priority }), ...saidTimes(plan, before.time) };
  act({
    kind: 'task', path: 'asks/task', room, after: isNew && thenGive(overlay), key: task ? task.key : undefined, said: isNew ? (plan.goal ? 'Created the goal' : 'Created the task') : 'Planned', sheet: overlay,
    body: { ask: 'plan', from: 'user', task: isNew ? { new: { act: 'new', ...newTaskBody(overlay) } } : { known: task.key }, plan: said, sure },
  });
}

// What it belongs to, what comes before it, and what can go wrong.
const RISK_CHOICES = [['', 'Nothing bad', 'It begins without your yes.'], ['money', 'Money can be lost', ''], ['private_data', 'Private data can become known', ''], ['access', 'The wrong people can get in', ''], ['no_way_back', 'It cannot be undone', '']];
function planFields(overlay, task) {
  const { plan } = overlay;
  const key = task ? task.project : (projectFor(overlay) || {}).key;
  const others = openTasks().filter((one) => one.project === key && one.key !== (task || {}).key);
  const goals = others.filter(isGoal);
  const set = (name) => (value) => {
    plan[name] = value || null;
    draw();
  };
  const choice = (id, label, options, value, choose) => h('div', { key: id, class: 'line' }, h('span', { class: 'small medium grow' }, label), menuButton(id, `${label} ${(options.find(([one]) => one === (value || '')) || options[0])[1]}`, oneLine((options.find(([one]) => one === (value || '')) || options[0])[1], 34), options, value || '', choose));
  const nameOf = (one) => (others.find((other) => other.key === one) || { title: '' }).title;
  const free = others.filter((one) => !isGoal(one) && !plan.after.includes(one.key));
  return h('div', { key: 'plan', class: 'lines plan-fields' },
    !task && h('label', { class: 'line permission' }, h('input', { type: 'checkbox', checked: plan.goal, onchange: (event) => {
      Object.assign(plan, { goal: event.target.checked, part_of: null, after: [] });
      draw();
    } }), h('span', { class: 'lines' }, h('span', { class: 'medium' }, 'This is a goal'), h('span', { class: 'small soft' }, 'It takes several tasks. The lead plans them, and you finish the goal at the end.'))),
    choice('task-priority', 'How important is it?', PRIORITIES.map(([id, name]) => [id, name, '']), plan.priority, set('priority')),
    timeFields(plan),
    !plan.goal && goals.length > 0 && choice('task-goal', 'Part of a goal', [['', 'No goal', ''], ...goals.map((one) => [one.key, one.key, oneLine(one.title, 80)])], plan.part_of, set('part_of')),
    !plan.goal && (free.length > 0 || plan.after.length > 0) && h('div', { key: 'after', class: 'lines' }, h('div', { class: 'line wraps' }, h('span', { class: 'small medium grow' }, 'What has to be done before it?'),
      menuButton('task-after', 'Add a task that comes before it', 'Add a task', free.map((one) => [one.key, one.key, oneLine(one.title, 80)]), null, (value) => {
        plan.after = [...plan.after, value];
        draw();
      }, !free.length ? 'There is no other open task' : plan.after.length >= 8 ? 'Eight are enough' : null)),
    plan.after.map((one) => h('div', { key: one, class: 'line' }, h('span', { class: 'grow small two-lines' }, `${one} ${oneLine(nameOf(one), 80)}`), iconButton('X', `${one} does not have to come before it`, () => {
      plan.after = plan.after.filter((other) => other !== one);
      draw();
    })))),
    !plan.goal && choice('task-risk', 'What can go wrong?', RISK_CHOICES, plan.risk, set('risk')),
    !plan.goal && plan.risk && note('It is risky work then: you allow it before the work, and you finish it.'));
}
