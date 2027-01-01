// How it goes: what was finished on each of the last days, and four honest numbers about
// the work. All are about tasks, and none about an agent.

function trendPart(flow) {
  if (flow.rules.preset === 'off') return null;
  const { trend } = flow;
  if (!trend) return section('trend', 'How it goes', null, block({}, note('Too few tasks were finished to say anything true. After five you see here how long work takes, and how much of it waits for you.')));
  const { done, median_ms: median, you_ms: you, first_try_percent: first, came_back: back } = trend;
  const sum = done.reduce((all, one) => all + one, 0);
  const facts = [
    median !== null && median !== undefined && [lasts(median), 'from the first work until a task is done'],
    you !== null && you !== undefined && [lasts(you), 'of it a task waits for you'],
    first !== null && first !== undefined && [`${first} of 100`, 'pass the review at the first try'],
    [String(back), back === 1 ? 'task was done and had to be opened again' : 'tasks were done and had to be opened again'],
  ].filter(Boolean);
  return section('trend', 'How it goes', null, block({ class: 'trend' },
    h('div', { class: 'trend-bars-part' }, h('p', { class: 'medium' }, `${plural(sum, 'task', 'tasks')} done in ${done.length} days`), trendBars(done)),
    h('dl', { class: 'trend-facts' }, facts.map(([value, about]) => h('div', { key: about }, h('dt', { class: 'strong' }, value), h('dd', { class: 'small soft' }, about)))),
    h('p', { class: 'small soft trend-usual' }, 'Half of the tasks took less than these times, and half took more.')));
}

function dayOf(index, count) {
  const date = new Date(now() - (count - 1 - index) * DAY);
  return index === count - 1 ? 'the last 24 hours' : `${DAYS[date.getDay()]} ${date.getDate()} ${MONTHS[date.getMonth()]}`;
}

function trendBars(done) {
  const most = Math.max(...done, 1);
  const said = done.map((count, index) => (count ? `${dayOf(index, done.length)}: ${count}` : null)).filter(Boolean).join(', ');
  return h('div', { class: 'trend-chart', role: 'img', 'aria-label': `Tasks done for each day. ${said || 'None'}` },
    h('div', { class: 'trend-bars' }, done.map((count, index) => h('div', { key: `day ${index}`, class: 'trend-day', 'data-tip': `${plural(count, 'task', 'tasks')}, ${dayOf(index, done.length)}` },
      count === most && done.indexOf(count) === index && h('span', { class: 'small medium' }, count),
      h('div', { class: count ? 'bar' : 'bar none', css: { height: count ? `${Math.max(8, Math.round((count / most) * 72))}px` : '2px' } })))),
    h('div', { class: 'line small soft trend-ends', 'aria-hidden': 'true' }, h('span', null, dayOf(0, done.length)), h('span', { class: 'grow' }), h('span', null, 'Now')));
}

// One line for each project, on the page with all tasks. `before` keeps its room.
function overviewPart(before) {
  const { found, failure } = flowsNow();
  if (isLocked()) return null;
  if (!found) return failure || !isOnline() ? null : before();
  const projects = found.projects || [];
  if (!projects.length) return null;
  return section('projects', 'Projects', null, block({ class: 'rows' }, projects.map(overviewLine)));
}

function overviewLine(flow) {
  const { project, name, rules, stages, for_you: yours, stuck } = flow;
  const isFree = rules.preset === 'off';
  const shown = stages.filter(({ stage, count }) => count > 0 && !['later', 'done'].includes(stage));
  const total = shown.reduce((all, { count }) => all + count, 0);
  const words = shown.map(({ stage, count }) => `${count} ${stage === 'you' ? 'you finish' : stageLook(stage)[1].toLowerCase()}`).join(', ') || 'No open tasks';
  return row({ key: `project ${project}`, height: null, bleed: true, leads: true, name: [`Open ${name}`, `checks ${levelWord(rules)}`, words, yours.length && `${yours.length} wait for you`].filter(Boolean).join(', ') }, () => showProject(project, 'way'),
    h('span', { class: 'lines grow overview' },
      h('span', { class: 'line wraps' }, word(oneLine(name, 60), 'medium'), faint(`${project} · ${isFree ? 'Agents work free' : `Checks: ${levelWord(rules)}`}`),
        yours.length > 0 && badge('HAND_PALM', `Your turn: ${yours.length}`, 'warn'), stuck.length > 0 && badge('WARNING', `Stuck: ${stuck.length}`, 'bad')),
      total > 0 && h('span', { class: 'stage-bar', 'aria-hidden': 'true' }, shown.map(({ stage, count }) => h('span', { key: stage, class: `part-${stage}`, css: { 'flex-grow': count }, 'data-tip': `${stageLook(stage)[1]}: ${count}` }))),
      h('span', { class: 'line wraps small soft' }, shown.length ? shown.map(({ stage, count }) => h('span', { key: stage, class: 'line stage-key' }, h('span', { class: `dot part-${stage}` }), `${count} ${stage === 'you' ? 'you finish' : stageLook(stage)[1].toLowerCase()}`)) : words)));
}
