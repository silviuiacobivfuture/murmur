// Goals: results that take several tasks. Their tasks in order, how far they are, and
// what is still open about them.

function goalsPart(flow) {
  const goals = flow.goals || [];
  if (!goals.length) return null;
  return section('goals', goals.length === 1 ? 'Goal' : 'Goals', null, block({ class: 'rows' }, goals.map((goal) => {
    const [done, all] = goal.place.parts || [0, 0];
    const mark = markOfTask(goal);
    const isDone = goal.stage === 'done';
    const asks = goal.tasks.map((key) => taskIn(flow, key)).filter((task) => task && ((task.place || {}).questions || []).length);
    return row({ key: `goal ${goal.key}`, height: null, bleed: true, leads: true, name: [goal.title, goal.key, `${done} of ${all} tasks done`, mark && mark.word].filter(Boolean).join(', ') }, () => openTask(goal.key),
      icon(isDone ? 'CHECK_CIRCLE' : 'STACK', 20, isDone ? 'good' : 'accent'),
      h('span', { class: 'lines grow goal-line' }, h('span', { class: 'medium two-lines' }, oneLine(goal.title, 100)),
        progress(all ? done / all : 0, `${done} of ${all} tasks done`),
        h('span', { class: 'line wraps small soft' }, `${goal.key} · ${done} of ${all} tasks done`, mark && badge(mark.glyph, mark.word, mark.isYours ? 'warn' : 'plain', mark.about), asks.length > 0 && badge('HAND_PALM', `${plural(asks.length, 'task waits', 'tasks wait')} for an answer`, 'warn'))));
  })));
}

// Each after those that it waits for.
function inOrder(tasks) {
  const left = [...tasks];
  const sorted = [];
  while (left.length) {
    const next = left.findIndex(({ place }) => !((place || {}).after || []).some((key) => left.some((task) => task.key === key)));
    sorted.push(...left.splice(Math.max(next, 0), 1));
  }
  // What is done comes first.
  return [...sorted.filter(({ state: how }) => how === 'done'), ...sorted.filter(({ state: how }) => how !== 'done')];
}

// On the page of a goal: its plan.
function goalPart(task) {
  flowsNow();
  const flow = flowOf(task.project);
  const goal = flow && (flow.goals || []).find(({ key }) => key === task.key);
  if (!goal) return null;
  const parts = inOrder(goal.tasks.map((key) => taskIn(flow, key)).filter(Boolean));
  const [done, all] = goal.place.parts || [0, 0];
  const isOpen = goal.stage !== 'done';
  const risky = parts.filter(({ place, state: how }) => how !== 'done' && (place || {}).asks_first);
  return section('plan', 'The plan', null,
    h('p', { class: 'soft' }, `${done} of ${all} tasks done`), progress(all ? done / all : 0, `${done} of ${all} tasks done`),
    isOpen && note('The work has begun by itself. You can change the plan or stop it at any time.'),
    risky.length > 0 && h('p', { class: 'line top' }, icon('WARNING', 18, 'warn'), h('span', null, `${plural(risky.length, 'risky task asks', 'risky tasks ask')} you before the work: ${risky.map(({ key }) => key).join(', ')}.`)),
    h('ol', { class: 'plan' }, parts.map((one, index) => planStep(one, index, flow))));
}

function planStep(task, index, flow) {
  const { key, title, state: how } = task;
  const place = task.place || {};
  const stage = (flow.stages.find(({ tasks }) => tasks.some((one) => one.key === key)) || { stage: how }).stage;
  const [glyph, name, tone] = stageLook(stage);
  return h('li', { key, class: how === 'done' ? 'is-done' : '' }, row({ height: null, bleed: true, leads: true, name: `${index + 1}. ${plainLine(title, 100)}, ${name}` }, () => openTask(key),
    icon(glyph, 20, tone), h('span', { class: 'lines grow' }, h('span', { class: 'medium two-lines' }, `${index + 1}. ${plainLine(title, 100)}`),
      h('span', { class: 'line wraps small soft' }, `${key} · ${name}`,
        (place.after || []).length > 0 && h('span', null, `After ${place.after.join(' and ')}`),
        place.careful && how !== 'done' && badge('WARNING', `Risky: ${RISKS[place.careful]}`, 'warn'),
        (place.questions || []).length > 0 && badge('HAND_PALM', 'Waits for your answer', 'warn')))));
}
