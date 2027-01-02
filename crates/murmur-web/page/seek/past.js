// What was decided and changed: by whom, on which machine, and why.

const PAST_KINDS = [['', 'All', ''], ['decision', 'Decisions', 'What somebody allowed, refused, answered or finished'], ['task', 'Tasks', 'What happened to tasks'], ['agent', 'Agents', 'Who leads, policies, and agents that left'], ['room', 'Room', 'Its machines, people and settings']];
const PAST_LOOKS = { decision: ['HAND_PALM', 'accent'], task: ['CHECK_SQUARE', 'agent'], agent: ['ROBOT', 'plain'], room: ['STACK', 'plain'] };

function choosePast(kind, agent) {
  Object.assign(seek, { kind, agent, lines: null, more: null, isLoading: false, problem: null });
}

async function loadPast(before = null) {
  const { turn } = here;
  const { kind, agent } = seek;
  const isOld = () => turn !== here.turn || seek.kind !== kind || seek.agent !== agent;
  Object.assign(seek, { isLoading: true, problem: null });
  draw();
  try {
    const { lines, next } = await call('asks/find', { ask: 'past', kind: kind || null, ...(agent && { agent: address(agent) }), before, limit: 40 });
    if (isOld()) return;
    Object.assign(seek, { lines: [...((before && seek.lines) || []), ...lines], more: next });
  } catch (failure) {
    if (isOld()) return;
    if (!isPinMissing(failure)) seek.problem = failure;
  }
  seek.isLoading = false;
  draw();
}

function pastPart() {
  if (isLocked()) return [lockedPart()];
  const { kind, agent, lines, more, isLoading, problem } = seek;
  if (!lines && !isLoading && !problem) loadPast();
  return [
    h('div', { key: 'filter', class: 'line wraps' }, menuButton('past-kind', `Show: ${PAST_KINDS.find(([value]) => value === kind)[1]}`, `Show: ${PAST_KINDS.find(([value]) => value === kind)[1]}`, PAST_KINDS, kind, (next) => {
      choosePast(next, agent);
      draw();
    }), menuButton('past-agent', `By: ${agent || 'Everybody'}`, `By: ${agent || 'Everybody'}`, whoDid(agent), agent, (next) => {
      choosePast(kind, next);
      draw();
    }), iconButton('ARROWS_CLOCKWISE', 'Read it again', () => loadPast(), { blocked: blocked() || (isLoading ? 'It is loading' : null) })),
    problem && h('div', { key: 'problem', class: 'notice bad' }, h('h2', { class: 'strong' }, 'The history was not loaded'), failureLines(problem), line(button('Try again', () => loadPast()))),
    !lines ? !problem && waitFor('Loading the history')
      : !lines.length && !more ? empty('CLOCK', 'Nothing yet', agent ? 'This agent did nothing of this kind in this room.' : kind ? 'Nothing of this kind has happened in this room.' : 'What you allow, answer and change in this room is listed here.')
        : column('past', WIDEST, byDay(lines).map(([day, some]) => section(day, day, null, block({ class: 'rows' }, some.map(pastLine)))),
          more && h('div', { key: 'more', class: 'line' }, button(isLoading ? 'Loading' : 'Show what was before', () => loadPast(more), { blocked: blocked() || (isLoading ? 'It is loading' : null) })),
          !more && h('p', { key: 'end', class: 'small soft' }, 'This is the beginning of what is kept.')),
  ];
}

// One that left did something too.
const whoDid = (agent) => [['', 'Everybody', ''], ...[...new Set([...allAgents(), ...(agent ? [agent] : [])])].sort().map((who) => [who, who, ''])];

function dayTitle(millis) {
  const [then, today] = [new Date(millis), new Date(now())].map((date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()));
  const days = Math.round((today - then) / DAY);
  return days < 1 ? 'Today' : days === 1 ? 'Yesterday' : `${DAYS[then.getDay()]} ${then.getDate()} ${MONTHS[then.getMonth()]}${then.getFullYear() === today.getFullYear() ? '' : ` ${then.getFullYear()}`}`;
}

function byDay(lines) {
  const days = new Map();
  for (const one of lines) {
    const day = dayTitle(one.at.millis);
    days.set(day, [...(days.get(day) || []), one]);
  }
  return [...days];
}

const byWhom = ({ by }) => ({ you: () => 'You', murmur: () => 'murmur', other: () => oneLine(by.name || 'Somebody', 40), agent: () => at(by.agent) }[by.by] || (() => 'Somebody'))();

function pastLine(one) {
  const { id, at: time, kind, machine, what, note: said, task, unproven, by } = one;
  const [glyph, tone] = PAST_LOOKS[kind] || ['CLOCK', 'plain'];
  const who = byWhom(one);
  const text = [h('span', null, by.by === 'agent' && agentAt(who) ? agentName(who) : h('span', { class: `medium ${by.by === 'other' ? 'guest' : ''}` }, who), ' ', plainLine(what, 240)),
    said && h('span', { class: 'soft two-lines' }, `“${unmarked(said)}”`),
    h('span', { class: 'line wraps small soft' }, h('span', { 'data-tip': exact(time.millis) }, `${when(time.millis)} · on ${machine}`), task && faint(task), unproven && badge('WARNING', 'Without the PIN, so perhaps by a program', 'warn'))];
  const inside = [icon(glyph, 20, tone), h('span', { class: 'lines grow past-text' }, text)];
  return task ? row({ key: idOf(id), height: null, bleed: true, leads: true }, () => openTask(task), ...inside) : h('div', { key: idOf(id), class: 'line top past-line' }, ...inside);
}
