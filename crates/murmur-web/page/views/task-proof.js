// The way that a task has gone, and what shows that its result is real.

// What the Human writes about a task, besides what they do with it.
const TASK_WRITES = {
  edit: ['PENCIL_SIMPLE', 'Change the text', 'What it is about, and when it is done.', 'Changed'],
  plan: ['STACK', 'Goal, order, priority, time and risk', 'What it belongs to, what comes before it, how important it is, when it is due, and what can go wrong.', 'Planned'],
};

// How long it was in each state until now, from what happened.
function timesOf(steps) {
  if (!steps) return null;
  const all = {};
  steps.forEach(({ state: how, at: since }, index) => {
    const next = steps[index + 1];
    all[how] = (all[how] || 0) + (next ? next.at : now()) - since;
  });
  return all;
}

// The stages with who does each and how long it took. Where it is now stands out.
function wayOf(task) {
  const { state: how, worker, reviewer, steps = null, marks } = task;
  if (['cancelled', 'later'].includes(how) || taskProjects().some((project) => project.key === task.project && levelName(project) === 'Off')) return null;
  const isYours = marks.some(({ mark }) => mark === 'needs_finish') || Boolean((task.place || {}).careful) || roomNow().finisher === 'human';
  const { lead } = state.status;
  const name = (who, none) => (who ? titleOf(at(who)) : none);
  const all = [['to_do', name(lead, 'No lead')], ['in_work', name(worker, 'Nobody yet')], ['review', name(reviewer, lead ? name(lead) : 'Nobody yet')], ...(isYours ? [['you', '']] : []), ['done', '']];
  const now_ = isYours && how === 'review' && marks.some(({ mark }) => mark === 'needs_finish') ? 'you' : how;
  const place = all.findIndex(([stage]) => stage === now_);
  const times = timesOf(steps);
  const { rounds = 0 } = task;
  return h('ol', { key: 'way', class: 'task-way', 'aria-label': 'The way of this task' }, all.map(([stage, who], index) => {
    const [glyph, label, tone] = stage === 'you' ? ['HAND_PALM', 'You finish it', 'warn'] : taskState(stage);
    const time = stage === 'you' || !times ? null : times[stage];
    return h('li', { key: stage, class: index < place ? 'was' : index === place ? 'is' : 'comes', 'aria-current': index === place ? 'step' : null },
      h('span', { class: 'way-mark' }, icon(index < place ? 'CHECK_CIRCLE' : glyph, 22, index < place ? 'good' : index === place ? tone : 'plain')),
      h('span', { class: 'small medium' }, label), who && h('span', { class: 'small soft cut', 'data-tip': who }, who),
      // Its time comes a moment later, and has its line already.
      !times && index <= place && !['you', 'done'].includes(stage) && h('span', { class: 'small', 'aria-hidden': 'true' }, '\u00a0'),
      time > 0 && index <= place && stage !== 'done' && h('span', { class: 'small soft' }, span(now() - time)),
      stage === 'review' && rounds > 0 && h('span', { class: 'small bad' }, `Back ${rounds}×`));
  }));
}

// Why nobody can begin it now, as murmur says it.
function heldBack({ place = {}, state: how }) {
  if (!place.not_ready || !OPEN_STATES.includes(how)) return null;
  const [first] = place.after || [];
  return h('section', { key: 'held', class: 'notice', 'aria-label': 'Not ready' }, h('div', { class: 'line wraps' }, icon('LOCK', 18),
    h('div', { class: 'lines grow' }, h('h2', { class: 'strong' }, 'Nobody can begin it now'), note(`${place.not_ready.charAt(0).toUpperCase()}${place.not_ready.slice(1)}.`)),
    first && button(`Open ${first}`, () => openTask(first))));
}

function proofPart({ proof, program }) {
  const points = (proof && proof.points) || [];
  if (!points.length && !program) return null;
  return taskPart('Proof',
    points.length > 0 && h('ol', { class: 'proof' }, points.map(({ point, tried }, index) => h('li', { key: `point ${index}` }, icon('CHECK_CIRCLE', 20, 'good'),
      h('div', { class: 'lines grow' }, h('p', { class: 'medium' }, unmarked(point)), h('p', { class: 'small soft' }, 'The reviewer tried it'), h('p', { class: 'text soft' }, unmarked(tried)))))),
    program && h('div', { key: 'program', class: 'line top' }, icon(program.passed ? 'CHECK_CIRCLE' : 'WARNING', 20, program.passed ? 'good' : 'warn'),
      h('div', { class: 'lines grow' }, h('p', { class: 'medium' }, program.passed ? 'The check command ended well' : 'murmur did not see the check command end well'), h('p', null, h('code', null, program.command)), h('p', { class: 'small soft' }, when(program.passed || program.at)))));
}

function answersPart({ answers = [] }) {
  if (!answers.length) return null;
  return taskPart('Questions', h('dl', { class: 'asked' }, answers.map(({ ask, answer }, index) => h('div', { key: `ask ${index}` }, h('dt', { class: 'medium' }, unmarked(ask)),
    h('dd', { class: 'line top' }, answer ? [icon('CHECK', 18, 'good'), h('span', { class: 'text' }, unmarked(answer))] : [icon('HAND_PALM', 18, 'warn'), h('span', null, 'Waits for your answer. '), button('Answer', () => openView('Home'), { small: true })])))));
}
