// The time of one task: when it is due, where its time went, and which checks ran on
// which commit. The window has the same words in `task_time.rs` and `task_times.rs`.

const SPENT_ON = [['waiting', 'Waiting'], ['work', 'Work'], ['test', 'Test'], ['review', 'Review'], ['you', 'Waiting for you']];

// As `long` in murmur-proto: "1 h 20 min".
function long(millis) {
  const [days, hours, minutes] = [Math.floor(millis / DAY), Math.floor((millis % DAY) / HOUR), Math.floor((millis % HOUR) / MINUTE)];
  const parts = days ? [plural(days, 'day', 'days'), hours && `${hours} h`] : [hours && `${hours} h`, minutes && `${minutes} min`];
  return parts.filter(Boolean).join(' ') || 'less than a minute';
}

function spentUntilNow({ spent = {}, now: goes }) {
  const all = { ...spent };
  if (goes) all[goes[0]] = (all[goes[0]] || 0) + Math.max(0, now() - goes[1]);
  return all;
}
const SOON = 2 * HOUR;
// As `TaskTime` in murmur-proto decides it.
function timeLook(time) {
  const { due, expect, usual } = time;
  const spent = spentUntilNow(time);
  const worked = (spent.work || 0) + (spent.test || 0);
  const limit = expect || (usual ? Math.max(usual * 3, SOON) : null);
  const left = due ? due - now() : null;
  return { spent, left, isOver: limit !== null && worked > limit, isLate: left !== null && left <= 0, isSoon: left !== null && left > 0 && left < Math.max((expect || usual || 0) - worked, SOON) };
}

// The most important first, as `Priority` in murmur-proto.
const PRIORITIES = [['urgent', 'Urgent', 'ARROW_UP', 'warn'], ['high', 'High', 'ARROW_UP', 'warn'], ['medium', 'Medium', 'ARROWS_DOWN_UP', 'plain'], ['low', 'Low', 'ARROW_DOWN', 'plain'], ['none', 'No priority', 'ARROWS_DOWN_UP', 'plain']];
const priorityBadge = ({ priority = 'none' } = {}) => {
  const [id, name, glyph, tone] = PRIORITIES.find(([one]) => one === priority) || PRIORITIES[4];
  return id === 'none' ? null : badge(glyph, `${name} priority`, tone);
};

const timeOf = ({ place }) => (place || {}).time || {};
function timeBadges(task) {
  const time = timeOf(task);
  if (!OPEN_STATES.includes(task.state)) return null;
  const { isLate, isSoon } = timeLook(time);
  const all = [priorityBadge(task.place), time.written && badge('HOURGLASS', WRITTEN, 'warn', 'Its agent wrote it. Its tests did not run yet.'), isLate ? badge('WARNING', 'Late', 'bad') : isSoon && badge('CLOCK', 'Nearly late', 'warn')].filter(Boolean);
  return all.length ? h('div', { key: 'time badges', class: 'line wraps' }, all) : null;
}

function timePart(task) {
  const time = timeOf(task);
  const isOpen = OPEN_STATES.includes(task.state);
  const { spent, left, isOver } = timeLook(time);
  const over = isOver ? '. It takes longer than expected' : '';
  const lines = [
    time.due && ['Due', `${dayByUtc(time.due)}${!isOpen ? '' : left > 0 ? `, ${long(left)} left` : `, late for ${long(-left)}`}`],
    time.expect ? ['Should take', `${long(time.expect)}${over}`] : time.usual && ['Should take', `usually ${long(time.usual)}${over}`],
    time.written && isOpen && [WRITTEN, `for ${long(now() - time.written)}${time.commit ? `, commit ${oneLine(time.commit, 64)}` : ''}`],
    ...SPENT_ON.map(([on, name]) => spent[on] > 0 && [name, long(spent[on])]),
  ].filter(Boolean);
  const { checks = [] } = time;
  return [
    lines.length > 0 && taskPart('Time', h('dl', { class: 'facts' }, lines.map(([name, said]) => h('div', { key: name, class: 'value' }, h('dt', { class: 'value-name soft' }, name), h('dd', { class: 'grow medium' }, said))))),
    checks.length > 0 && taskPart('Checks that ran', h('ul', { class: 'steps' }, [...checks].reverse().map(({ command, commit, passed, at: ran, seen }) => h('li', { key: `run ${ran} ${command}`, class: 'line top' }, icon(passed ? 'CHECK_CIRCLE' : 'WARNING', 20, passed ? 'good' : 'bad'),
      h('div', { class: 'lines grow' }, h('p', null, h('code', null, clean(command))), h('p', { class: 'small soft' }, `${passed ? 'Passed' : 'Failed'} on ${oneLine(commit, 64)}, ${seen ? 'murmur saw it' : 'its agent says so'}, ${when(ran)}`))))),
    note('A check that passed counts until the commit changes. It need not run again.')),
  ];
}

// What somebody types: "90m", "2h" or "1d". As `length_of` in murmur-proto.
function lengthOf(typed) {
  const found = /^(\d{1,6})\s*([mhd])$/.exec(typed.trim());
  const length = found && Number(found[1]) * { m: MINUTE, h: HOUR, d: DAY }[found[2]];
  return length > 0 && length <= 60 * DAY ? length : null;
}
function lengthTyped(millis) {
  const minutes = Math.floor(millis / MINUTE);
  if (minutes > 0 && minutes % 1440 === 0) return `${minutes / 1440}d`;
  return minutes > 0 && minutes % 60 === 0 ? `${minutes / 60}h` : `${Math.max(minutes, 1)}m`;
}
// The end of that day by UTC. There is no 30 February.
function dayEnd(typed) {
  const found = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(typed.trim());
  if (!found) return null;
  const [year, month, day] = found.slice(1).map(Number);
  const end = Date.UTC(year, month - 1, day + 1) - 1;
  return year >= 1970 && end > 0 && dayByUtc(end) === [year, two(month), two(day)].join('-') ? end : null;
}

const typedTimes = ({ due, expect } = {}) => ({ due: due ? dayByUtc(due) : '', expect: expect ? lengthTyped(expect) : '' });
const NO_DAY = 'Write a day such as 2027-01-05';
const NO_LENGTH = 'Write a time such as 90m, 2h or 1d';
const timesLack = ({ due, expect }) => (due.trim() && !dayEnd(due) ? NO_DAY : expect.trim() && !lengthOf(expect) ? NO_LENGTH : null);
// Only what changed. 0 takes it away.
function saidTimes(plan, { due: dueBefore = null, expect: expectBefore = null } = {}) {
  const [due, expect] = [dayEnd(plan.due), lengthOf(plan.expect)];
  return { ...(due !== dueBefore && { due: due || 0 }), ...(expect !== expectBefore && { expect: expect || 0 }) };
}
function timeFields(plan) {
  const set = (name) => (value) => {
    plan[name] = value;
    draw();
  };
  return [
    checkedField('task-due', 'When has it to be done?', plan.due, set('due'), { hint: '2027-01-05', help: 'Optional. Your agents see how much time is left.', wrong: dayEnd(plan.due) ? null : { what: NO_DAY } }),
    !plan.goal && checkedField('task-expect', 'How long should it take?', plan.expect, set('expect'), { hint: '2h', help: 'Optional. Without it, murmur takes what is usual.', wrong: lengthOf(plan.expect) ? null : { what: NO_LENGTH } }),
  ];
}
