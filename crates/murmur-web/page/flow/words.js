// The checks of a project in plain words. The levels hold the same checks as in
// murmur-proto (`level.rs`), which a test compares.

const PRESETS = {
  off: ['Off', 'Agents work freely. murmur asks nothing of them and moves no task.', []],
  light: ['Light', 'For small things. Another agent looks at each result.', ['ready', 'order', 'review', 'careful', 'reminders']],
  normal: ['Normal', 'For most work. The reviewer tries each point and says what it saw.', ['ready', 'order', 'review', 'proof', 'program', 'careful', 'reminders']],
  strict: ['Strict', 'For money and private data. You allow and finish each task.', ['ready', 'order', 'review', 'proof', 'program', 'careful', 'you_finish', 'reminders']],
  own: ['Own choice', 'You chose each check.', []],
};

// Its name, what is so while it is on, what is so without it, and what it costs.
const CHECKS_SAID = {
  ready: ['Ready before the start', 'Nobody begins a task that does not say why, and when it is done.', 'Agents begin a task even if it does not say when it is done.', 'The lead writes a little more.'],
  order: ['Order of tasks', 'A task waits until the tasks before it are done.', 'Agents begin tasks in any order.', 'Some tasks wait for others.'],
  review: ['Review by another agent', 'Another agent looks at each result.', 'An agent finishes its own tasks.', 'A second agent works on each task.'],
  proof: ['Proof for each point', 'The reviewer tries each point and writes what it saw.', 'The reviewer only says yes or no.', 'Reviews take longer.'],
  program: ['Program check', 'The check command has to end well before a task goes to review.', 'No command has to end well.', 'The command runs for each task.'],
  careful: ['Ask before risky work', 'You allow work that can lose money, show private data, let somebody in, or cannot be undone. You also finish it.', 'Agents do risky work without asking you.', 'Such a task waits for you twice.'],
  you_finish: ['You finish every task', 'Only you finish tasks.', 'A reviewer finishes tasks without you.', 'Every task waits for you once.'],
  reminders: ['Reminders for stuck work', 'murmur reminds agents that say nothing, and shows you what is stuck.', 'Nobody is reminded, and stuck work is not shown.', 'A few more messages to agents.'],
};
const ALL_CHECKS = Object.keys(CHECKS_SAID);

const levelOf = (project) => (project && project.level) || { preset: 'light' };
const levelWord = ({ preset }) => (PRESETS[preset] || ['Unknown'])[0];
const checksOf = ({ preset, checks = [] }) => (preset === 'own' ? ALL_CHECKS.filter((check) => checks.includes(check)) : (PRESETS[preset] || PRESETS.light)[2]);
// Whether murmur then checks less, which only the Human may say.
const isLooser = (next, before) => checksOf(before).some((check) => !checksOf(next).includes(check)) || (before.preset === 'strict' && next.preset !== 'strict');

// The states of a task with these checks, and which are skipped. As
// `FlowRules::way_words` in murmur-proto.
function wayWords(has, isFree) {
  if (isFree) return 'murmur moves no task here.';
  const all = [['To do'], ['In work'], ['Review', 'review'], ['You finish it', 'you_finish'], ['Done']];
  const skipped = all.filter(([, check]) => check && !has(check)).map(([name]) => name);
  const way = all.map(([name]) => name).filter((name) => !skipped.includes(name)).join(' → ');
  const risky = has('careful') && !has('you_finish') ? ' You still finish risky tasks and goals.' : '';
  return skipped.length ? `${way}. Skipped: ${skipped.join(', ')}.${risky}` : `${way}. No state is skipped.`;
}
