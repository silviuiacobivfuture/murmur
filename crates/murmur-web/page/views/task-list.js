// The list of tasks, with its filters. It is loaded once somebody opens it, see
// `lateView`.

const newTaskButton = (options) => button('New task', () => openExtra('sheet', 'new', null, undefined, (taskProjects().find(({ key }) => key === board.project) || {}).id), { look: 'primary', blocked: blocked(), ...options });

// All tasks, and one page for each project.
function projectTabs() {
  const projects = taskProjects();
  if (!projects.length) return null;
  const tab = (key, name, tip) => h('button', { key: `tab ${key}`, type: 'button', class: `segment ${board.project === key ? 'selected' : ''}`, 'aria-current': board.project === key ? 'page' : null, 'data-tip': tip, onclick: () => showProject(key) }, name);
  return h('nav', { key: 'projects', class: 'segments', 'aria-label': 'Projects' }, tab('', 'All tasks', null), projects.map(({ key, name }) => tab(key, isPhone() ? key : oneLine(name, 30), `${oneLine(name, 80)}, ${key}`)));
}
const PROJECT_PARTS = [['way', 'CHECKS', 'Way of work'], ['list', 'CHECK_SQUARE', 'Tasks'], ['checks', 'SHIELD_CHECK', 'Checks']];

function projectView({ key, name, ...project }) {
  const { part } = board;
  const isOff = levelName(project) === 'Off';
  return [
    header(oneLine(name, 60), `${key} · ${isOff ? 'Agents work free' : `Checks: ${levelName(project)}`}`, newTaskButton({ icon: 'PLUS', bareIcon: isPhone() })),
    projectTabs(),
    h('div', { key: 'part', class: 'line wraps project-parts' }, segmented('Part of the project', PROJECT_PARTS, part, (next) => {
      board.part = next;
      draw();
    }), part !== 'checks' && planeAge()),
    planeProblem(),
    part === 'list' ? listPart(key) : lateView(flowScript, part === 'checks' ? 'checks' : 'way', key),
  ];
}

const planeProblem = () => plane() && plane().problem && h('div', { key: 'problem', class: 'notice bad' }, h('h2', { class: 'strong' }, `Plane does not answer. This is ${plane().at ? `from ${when(plane().at)}` : 'the last that is known'}, and changes wait`), failureLines(plane().problem));

// Keeps the room of the line for each project, which are read a moment later. What this
// page knows itself makes them as high as they will be.
const overviewGhost = () => ghost('projects', 'Reading the projects', section('projects', 'Projects', null, block({ class: 'rows' }, taskProjects().map(({ key, name, ...project }) => {
  const mine = openTasks().filter((task) => task.project === key);
  const [yours, stuck] = ['yours', 'stuck'].map((group) => mine.filter((task) => groupOf(task) === group).length);
  const states = [...new Set(mine.map(({ state: how }) => how))].filter((how) => how !== 'later');
  return row({ key, height: null, bleed: true, leads: true }, () => {}, h('span', { class: 'lines grow overview' },
    h('span', { class: 'line wraps' }, word(oneLine(name, 60), 'medium'), faint(`${key} · Checks: ${levelName(project)}`), yours > 0 && badge('HAND_PALM', `Your turn: ${yours}`, 'warn'), stuck > 0 && badge('WARNING', `Stuck: ${stuck}`, 'bad')),
    states.length > 0 && h('span', { class: 'stage-bar' }), h('span', { class: 'line wraps small soft' }, states.map((how) => h('span', { key: how, class: 'line stage-key' }, `1 ${taskState(how)[1]}`)), '\u00a0')));
}))));
const overviewNow = () => latePart(flowScript, 'overview', overviewGhost) || (!flowScript.made && !flowScript.failure && !isLocked() && isOnline() && overviewGhost());

function listPart(project) {
  const { group, closed } = board;
  const all = openTasks().filter((task) => !project || task.project === project);
  const proposed = group === 'closed' ? answeredSection(project) : !group && proposalsSection(project);
  const listed = (group === 'closed' ? (closed && closed.tasks) || [] : all).filter((task) => (!project || task.project === project) && (!group || group === 'closed' || groupOf(task) === group));
  return [
    // Also without an open task: the finished ones and who did what are behind it.
    taskFilters(all),
    group === 'closed' && closed && closed.failure && h('div', { key: 'failure' }, failureLines(closed.failure)),
    listed.length ? column('tasks', WIDEST, !project && !group && overviewNow(), proposed, byGroup(listed).map(taskGroup))
      : !project && !group && taskProjects().length ? column('tasks', WIDEST, overviewNow(), proposed, noTasks(true, group)) : [proposed, noTasks(true, group)],
  ];
}

function tasksView() {
  const { project } = tasksHere();
  const all = openTasks();
  const chosen = taskProjects().find(({ key }) => key === project);
  if (plane() && chosen) return projectView(chosen);
  const isOn = Boolean(plane() && taskProjects().length);
  return [
    header('Tasks', isOn ? `${all.length} open` : '', isOn && newTaskButton({ icon: 'PLUS', bareIcon: isPhone() })),
    isOn && roomLacks() && h('div', { key: 'not ready', class: 'line wraps' }, icon('WARNING', 18, 'warn'), h('div', { class: 'grow' }, note(`The room is not ready: it needs ${roomLacks()}. The lead gives out no tasks until then.`)), button('Open the room', () => openPart('state'))),
    isOn && projectTabs(),
    planeProblem(),
    isOn ? listPart('') : noTasks(false, ''),
  ];
}

const taskGroup = ([group, name, list]) => section(group, `${name} (${list.length})`, null, block({ class: 'rows' }, list.map((task) => taskLine(task))));

function noTasks(isOn, isFiltered) {
  const { closed, group } = board;
  if (!plane()) {
    return empty('CHECK_SQUARE', 'Tasks are off', 'With tasks, you write what you want, and your agents share the work. The list is kept in Plane, a program for projects that you or your company runs.',
      button('Connect Plane', () => openView('Plane'), { look: 'primary' }));
  }
  if (!isOn) {
    const [title, help] = roomNow().tasks ? ['No agent has a project yet', 'Your agents get tasks from the project that you give them.'] : ['Tasks are off in this room', 'Turn them on, and give your agents a project.'];
    return empty('CHECK_SQUARE', title, help, button('Open the room', () => openPart('tasks'), { look: 'primary' }));
  }
  if (group === 'closed' && !closed) return waitFor('Loading tasks');
  if (isFiltered) {
    return empty('CHECK_SQUARE', 'No such tasks', 'No task fits what you chose above.', button('Show all', () => {
      board.group = '';
      draw();
    }));
  }
  return empty('CHECK_SQUARE', 'No open tasks', 'Write what you want to have. The lead gives it to an agent.', newTaskButton());
}

function taskFilters(all) {
  const groups = [['', 'All open', 'What needs you first'], ...byGroup(all).map(([value, name, list]) => [value, name, plural(list.length, 'task', 'tasks')]), ['closed', 'Finished', 'Done and cancelled']];
  const choose = (name) => (value) => {
    board[name] = value;
    if (value === 'closed') loadClosed();
    draw();
  };
  const menu = (name, label, options) => {
    const text = (options.find(([value]) => value === board[name]) || options[0])[1];
    return menuButton(`tasks-${name}`, `${label}: ${text}`, text, options, board[name], choose(name));
  };
  return h('div', { key: 'filters', class: 'line wraps' }, menu('group', 'Which tasks', groups),
    button('Who did what', () => openSeekView(null, 'did'), { icon: 'CLOCK' }),
    !board.project && planeAge());
}

// How fresh the list is, and the way to look at once.
function planeAge() {
  const { at: seen, unsent } = plane();
  // On a phone the space is for the tasks, as long as the list is fresh.
  const isFresh = isPhone() && seen && !plane().problem && now() - seen < HOUR;
  return h('span', { key: 'age', class: 'line age' }, unsent > 0 && badge('CLOCK', `${plural(unsent, 'change', 'changes')} not in Plane yet`, 'warn'),
    !isFresh && faint(seen ? `Plane: ${when(seen)}` : 'Not read yet'),
    iconButton('ARROWS_CLOCKWISE', 'Look in Plane now', () => act({ kind: 'refresh', path: 'asks/task', body: { ask: 'refresh' } }), { blocked: blocked() }));
}

async function loadClosed() {
  const { turn } = here;
  let found;
  try {
    const { tasks, problem, proposals } = await call('asks/task', { ask: 'list', project: null, closed: true });
    found = { tasks: tasks.filter((task) => ['done', 'cancelled'].includes(task.state)), failure: problem, proposals };
  } catch (failure) {
    found = { tasks: [], failure };
  }
  if (turn === here.turn) tasksHere().closed = found;
  draw();
}
