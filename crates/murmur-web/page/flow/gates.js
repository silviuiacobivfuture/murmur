// One check of one task or goal: as the project says, on, off, or passed once. The window
// has the same words in `task_gates.rs`. Less than before needs the PIN.

const GATE_SETS = {
  project: ['As the project', 'The task has the checks of its project.'],
  on: ['On', 'It counts for this task, whatever the project says.'],
  off: ['Off', 'It does not count for this task.'],
  once: ['Pass once', 'Off until the task is past this check. Then it counts again.'],
};
const GATES_NOTE = 'You decide what counts here. Your agents hear it at once. Less than before needs your PIN.';
const GATE_PAST = 'The task is past this check';

// As `Check::is_past` in murmur-proto.
const isPastGate = (check, how) => !['later', 'to_do', 'in_work', 'review'].includes(how)
  || (['ready', 'order'].includes(check) && ['in_work', 'review'].includes(how)) || (check === 'program' && how === 'review');
const gatesOf = ({ place }) => (place || {}).gates || [];
const isOnBy = (set, inProject) => (set === 'project' ? inProject : set === 'on');

const inProjectOf = (task) => {
  const level = levelOf(projectOf(task.project));
  const on = checksOf(level);
  return (check) => on.includes(check) || (check === 'you_finish' && roomNow().finisher === 'human' && level.preset !== 'off');
};

function sendGate(key, what, said) {
  act({ kind: 'level', key, said, path: 'asks/task', body: { ask: 'gate', ...what } });
}

function setGate(task, check, next, before, inProject) {
  const [name, , without] = CHECKS_SAID[check];
  const said = `${name}: ${GATE_SETS[next][0]}, for ${task.key}`;
  const run = () => sendGate(task.key, { task: task.key, check, ...(next !== 'project' && { set: next }) }, said);
  if (!isOnBy(before, inProject) || isOnBy(next, inProject)) {
    run();
    return;
  }
  askForPin(askChange({
    title: `Check less for ${task.key}?`, changes: [[name, GATE_SETS[before][0], GATE_SETS[next][0]]],
    effects: { title: 'What changes', lines: [without, ...(isGoal(task) ? ['This counts for all tasks of the goal.'] : [])] },
    rest: 'the other checks, and the other tasks of the project.', yes: 'Check less', isDanger: true, run,
  }));
}

function gatesPart(task) {
  const level = levelOf(projectOf(task.project));
  if (isPastGate('review', task.state) || !projectOf(task.project) || level.preset === 'off') return null;
  const reason = blocked() || (guest() ? 'Only the owner of the room changes this' : null) || (isBusyLevel(task.key) ? 'The change is on its way' : null);
  const of = inProjectOf(task);
  return section('gates', isGoal(task) ? 'Checks of this goal' : 'Checks of this task', null, note(GATES_NOTE),
    h('div', { class: 'checks' }, ALL_CHECKS.map((check) => {
      const found = gatesOf(task).find((gate) => gate.check === check);
      const now = found ? found.set : 'project';
      const [name, does, without] = CHECKS_SAID[check];
      const isOn = isOnBy(now, of(check));
      const shown = found ? GATE_SETS[now][0] : `${GATE_SETS.project[0]}: ${isOn ? 'On' : 'Off'}`;
      const why = reason || (!isGoal(task) && isPastGate(check, task.state) ? GATE_PAST : null);
      return h('div', { key: check, class: 'check-line' }, h('div', { class: 'lines grow' }, h('span', { class: 'medium' }, name), h('span', { class: 'small soft' }, isOn ? does : without)),
        menuButton(`gate-${check}`, `${name}: ${shown}`, shown, Object.entries(GATE_SETS).map(([set, [word_, about]]) => [set, word_, about]), now, (next) => next !== now && setGate(task, check, next, now, of(check)), why));
    })));
}

// Each open task of a project that is not past it yet.
function passOnce(key, check) {
  const [name, , without] = CHECKS_SAID[check];
  askForPin(askChange({
    title: `Let the open tasks of ${key} pass this once?`, changes: [[name, 'On', GATE_SETS.once[0]]],
    effects: { title: 'What changes', lines: [without, 'This counts for the tasks that are open now. Later tasks have the check again.'] },
    rest: 'the checks of the project.', yes: 'Pass once', isDanger: true,
    run: () => sendGate(key, { project: key, check, set: 'once' }, `${name}: passed once in ${key}`),
  }));
}
