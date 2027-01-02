// The stages of a project in order: across where there is room, and else one below the
// other. A task can be dragged to another stage, or moved with its menu.

const SHOWN_IN_STAGE = 4;
const openStages = new Set();

// Who does it, below the word of a stage.
function whoDoes(stage, flow) {
  const { lead } = flows.found;
  const names = (role) => flow.people.filter(({ roles }) => roles.includes(role)).map(({ agent }) => titleOf(at(agent)));
  const few = (list, none) => (list.length > 2 ? plural(list.length, 'agent', 'agents') : list.join(', ') || none);
  return {
    later: 'Nobody yet', to_do: lead ? `${titleOf(at(lead))} gives it out` : 'There is no lead', in_work: few(names('worker'), 'There is no worker'),
    review: few(names('reviewer'), lead ? titleOf(at(lead)) : 'There is no reviewer'), you: 'You', done: 'The last 14 days',
  }[stage];
}

// What a task has to pass before it comes into a stage, and how many do not now.
function gateOf(stage, flow) {
  const has = (check) => flow.rules.checks.some((one) => one.check === check && one.on);
  const { program } = roomNow().projects.find(({ key }) => key === flow.project) || {};
  const tasks = (name) => (flow.stages.find((one) => one.stage === name) || { tasks: [] }).tasks;
  const count = (list, what) => (list.length ? `${plural(list.length, 'task', 'tasks')} ${what}` : null);
  if (stage === 'in_work') {
    const held = tasks('to_do').filter(({ place }) => place && (place.not_ready || place.asks_first || (place.questions || []).length));
    return [[has('ready') && 'ready', has('order') && 'in order', has('careful') && 'allowed if risky'], count(held, held.length === 1 ? 'does not pass yet' : 'do not pass yet')];
  }
  if (stage === 'review' || (stage === 'you' && !has('review'))) return [[has('program') && program && oneLine(program, 40)], null];
  if (stage === 'done' || stage === 'you') return [[has('review') && 'reviewed', has('proof') && 'each point tried', stage === 'done' && has('you_finish') && 'finished by you'], null];
  return [[], null];
}

function stagesPart(flow) {
  const isFree = flow.rules.preset === 'off';
  const isAcross = viewWidth() >= 900;
  // What waits for later is no step on the way.
  const later = flow.stages.find(({ stage }) => stage === 'later');
  const all = flow.stages.filter(({ stage }) => stage !== 'later' && (!isFree || stage !== 'review'));
  const back = flow.stages.filter(({ stage }) => ['in_work', 'review'].includes(stage)).flatMap(({ tasks }) => tasks).filter(({ rounds }) => rounds > 0).length;
  const place = (name) => all.findIndex(({ stage }) => stage === name) + 1;
  const hasArc = back > 0 && place('review') > 0;
  const word = `${plural(back, 'task', 'tasks')} came back`;
  return [
    section('stages', isFree ? 'Tasks' : 'The way of a task', button('As a list', () => showProject(flow.project, 'list')),
      !isFree && note(wayWords((check) => flow.rules.checks.some((one) => one.check === check && one.on), false)),
      h('div', { class: `stages ${isAcross ? 'across' : 'down'} ${hasArc && isAcross ? 'has-arc' : ''}`, css: { '--stages': all.length } },
        hasArc && isAcross && h('div', { key: 'arc', class: 'stage-arc', css: { 'grid-column': `${place('in_work')} / ${place('review') + 1}` } }, h('span', { class: 'small medium' }, icon('ARROW_BEND_UP_LEFT', 14, 'own'), word)),
        all.map((one) => stageBox(one, flow, !isAcross && one.stage === 'review' && hasArc ? word : null)))),
    later && later.count > 0 && section('later', `Later (${later.count})`, null, block({ class: 'stage-tasks later', 'data-stage': 'later' }, stageTasks(later, flow))),
  ];
}

function stageBox(one, flow, back) {
  const { stage, count, usual_ms: usual } = one;
  const [glyph, name, tone] = stageLook(stage);
  const [asks, held] = flow.rules.preset === 'off' ? [[], null] : gateOf(stage, flow);
  const passes = asks.filter(Boolean);
  return h('section', { key: `stage ${stage}`, class: `stage ${count ? '' : 'bare'}`, 'data-stage': stage, 'aria-label': `${name}, ${plural(count, 'task', 'tasks')}` },
    h('div', { class: 'stage-dot' }, icon(glyph, 18, tone)),
    h('div', { class: 'stage-head' },
      h('h3', { class: 'line' }, h('span', { class: 'stage-count' }, count), h('span', { class: 'medium' }, name)),
      h('p', { class: 'small soft' }, whoDoes(stage, flow)),
      usual !== null && usual !== undefined && h('p', { class: 'small soft' }, `Usually ${lasts(usual)}`),
      passes.length > 0 && h('button', { type: 'button', class: 'stage-gate small', onclick: () => showProject(flow.project, 'checks'), 'data-tip': 'Change what murmur checks' }, icon('SHIELD_CHECK', 14, 'own'), h('span', null, `Checked before: ${passes.join(', ')}`)),
      held && badge('LOCK', held, 'warn'), back && badge('ARROW_BEND_UP_LEFT', back, 'bad')),
    h('div', { class: 'stage-tasks' }, stageTasks(one, flow)));
}

function stageTasks({ stage, count, tasks }, flow) {
  const id = `${flow.project} ${stage}`;
  const most = openStages.has(id) ? tasks.length : SHOWN_IN_STAGE;
  const more = count - Math.min(most, tasks.length);
  return [
    tasks.slice(0, most).map((task) => stageTask(task, stage, flow)),
    !tasks.length && h('p', { key: 'none', class: 'small soft stage-none' }, 'No task here'),
    (more > 0 || openStages.has(id)) && button(openStages.has(id) ? 'Show fewer' : `Show ${more} more`, () => {
      if (!openStages.delete(id)) openStages.add(id);
      draw();
    }, { key: 'more', small: true, 'aria-label': `${openStages.has(id) ? 'Show fewer' : `Show ${more} more`} in ${stageLook(stage)[1]}` }),
  ];
}

function stageTask(task, stage, flow) {
  const { key, title, entered, rounds } = task;
  const why = flow.stuck.filter((one) => one.key === key);
  const slow = why.map((one) => stuckWords(one)[0]);
  const has = (name) => why.some((one) => one.why === name);
  const place = task.place || {};
  const isDone = stage === 'done';
  const moves = movesOf(task);
  return h('div', { key: `task ${key}`, class: 'stage-task', 'data-task': key, onkeydown: (event) => stepStage(event, task, moves) },
    h('button', { type: 'button', class: 'stage-open', onclick: () => openTask(key), 'data-item': '', 'aria-label': [plainLine(title, 100), key, stageLook(stage)[1], ...slow, `since ${span(entered)}`].join(', ') },
      h('span', { class: 'medium' }, plainLine(title, 100)),
      h('span', { class: 'line wraps small soft' }, `${key} · ${isDone ? when(entered) : span(entered)}`, rounds > 0 && !isDone && !has('rounds') && badge('ARROW_BEND_UP_LEFT', `Round ${rounds + 1}`, 'plain', `Given back ${plural(rounds, 'time', 'times')}`)),
      !isDone && !has('outside') && turnMark(task, flows.found.lead),
      place.careful && !isDone && badge('WARNING', 'Risky', 'warn', `Risky: ${RISKS[place.careful] || 'something can go wrong'}`),
      !isDone && slow.map((text) => badge('WARNING', text, 'bad')),
      !isDone && place.not_ready && !turnIsYou(task) && badge('LOCK', `Not yet: ${oneLine(place.not_ready, 80)}`, 'plain')),
    moves.length > 0 && iconButton('DOTS_THREE_VERTICAL', `Move ${key}`, () => openMoves(task, moves), { id: `move-${key}`, tip: 'Move it (M)', 'aria-haspopup': 'menu' }));
}
const turnIsYou = ({ turn }) => Boolean(turn && turn.turn === 'you');
