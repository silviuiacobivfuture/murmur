// The list of tasks, with its filters. It is loaded once somebody opens it, see
// `lateView`.

const newTaskButton = (options) => button('New task', () => openExtra('sheet', 'new', null), { look: 'primary', blocked: blocked(), ...options });

function tasksView() {
  const { project, group, closed } = tasksHere();
  const all = openTasks();
  const listed = (group === 'closed' ? (closed && closed.tasks) || [] : all).filter((task) => (!project || task.project === project)
    && (!group || group === 'closed' || groupOf(task) === group));
  const isOn = Boolean(plane() && taskProjects().length);
  return [
    header('Tasks', isOn ? `${all.length} open` : '', isOn && newTaskButton({ icon: 'PLUS', bareIcon: isPhone() })),
    parts('Agents'),
    isOn && roomLacks() && h('div', { key: 'not ready', class: 'notice warn' }, h('div', { class: 'line wraps' }, h('div', { class: 'grow' }, note(`The room is not ready: it needs ${roomLacks()}. The lead gives out no tasks until then.`)), button('Open the room', () => openPart('ready')))),
    isOn && (all.length > 0 || group !== '') && taskFilters(),
    plane() && plane().problem && h('div', { key: 'problem', class: 'notice bad' }, h('h2', { class: 'strong' }, 'Plane does not answer. This list may be old'), failureLines(plane().problem)),
    group === 'closed' && closed && closed.failure && h('div', { key: 'failure' }, failureLines(closed.failure)),
    listed.length ? column('tasks', WIDEST, byGroup(listed).map(taskGroup)) : noTasks(isOn, group || project),
  ];
}

const taskGroup = ([group, name, list]) => homePart(group, `${name} (${list.length})`, null, card({ class: 'home-rows' }, list.map((task) => taskLine(task))));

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
      Object.assign(board, { project: '', group: '' });
      draw();
    }));
  }
  return empty('CHECK_SQUARE', 'No open tasks', 'Write what you want to have. The lead gives it to an agent.', newTaskButton());
}

function taskFilters() {
  const projects = taskProjects();
  const groups = [['', 'All open', 'What needs you first'], ...byGroup(openTasks()).map(([value, name, list]) => [value, name, plural(list.length, 'task', 'tasks')]), ['closed', 'Finished', 'Done and cancelled']];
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
    projects.length > 1 && menu('project', 'Project', [['', 'All projects', ''], ...projects.map(({ key, name }) => [key, key, oneLine(name, 80)])]),
    planeAge());
}

// How fresh the list is, and the way to look at once.
function planeAge() {
  const { at: seen, unsent } = plane();
  return h('span', { key: 'age', class: 'line age' }, unsent > 0 && badge('CLOCK', `${plural(unsent, 'change', 'changes')} not in Plane yet`, 'warn'),
    faint(seen ? `Plane: ${when(seen)}` : 'Not read yet'),
    iconButton('ARROWS_CLOCKWISE', 'Look in Plane now', () => act({ kind: 'refresh', path: 'asks/task', body: { ask: 'refresh' } }), { blocked: blocked() }));
}

async function loadClosed() {
  const { turn } = here;
  let found;
  try {
    const { tasks, problem } = await call('asks/task', { ask: 'list', project: null, closed: true });
    found = { tasks: tasks.filter((task) => ['done', 'cancelled'].includes(task.state)), failure: problem };
  } catch (failure) {
    found = { tasks: [], failure };
  }
  if (turn === here.turn) tasksHere().closed = found;
  draw();
}
