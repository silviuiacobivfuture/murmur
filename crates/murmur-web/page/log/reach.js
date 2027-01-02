// Who reaches whom: one sentence about the cause, and a table or, where the screen is
// small, a list.

// What one machine says about the way to another one: its colour, and two lines.
function wayTo(from, to) {
  const cell = (from.to || []).find((one) => one.to === to);
  const how = cell && cell.how;
  const time = how && how.reached && isTold(how.micros) ? latency(how.micros) : null;
  if (from.is_old || !how) {
    const last = time && from.at ? `Last: ${time}, ${timeOf(from.at)}` : from.at ? `Last heard of ${from.machine}: ${timeOf(from.at)}` : `${from.machine} said nothing yet`;
    return ['WARNING', 'warn', NOT_KNOWN, last];
  }
  if (!how.reached) return ['X_CIRCLE', 'bad', 'No answer', how.since ? `Since ${timeOf(how.since)}` : 'Not since murmur started'];
  const way = { true: 'Direct', false: 'Not direct, through a relay' }[how.direct] || 'Way not known';
  const isLossy = how.loss >= 50;
  return [isLossy ? 'WARNING' : 'CHECK', isLossy ? 'warn' : 'good', time || 'Reached', isLossy ? `${way}, ${percentOf(how.loss)} lost` : way];
}

const noteOf = ({ level, title, text, since }) => h('div', { key: title, class: `log-note ${level}`, role: 'note' },
  h('p', { class: 'line medium' }, icon(...(level === 'info' ? ['CHECK_CIRCLE', 18, 'good'] : ['WARNING', 18, 'bad'])), h('span', null, `${title}${since ? `, since ${timeOf(since)}` : ''}`)), h('p', { class: 'soft' }, withCode(text)));

function wayTable(look) {
  const names = look.machines.map(({ machine }) => machine);
  return h('div', { key: 'table', class: 'log-table' }, h('table', null,
    h('thead', null, h('tr', null, h('th', { scope: 'col' }, 'From'), names.map((name) => h('th', { key: name, scope: 'col' }, `to ${name}`)))),
    h('tbody', null, look.machines.map((from) => h('tr', { key: from.machine }, h('th', { scope: 'row' }, from.machine), names.map((to) => {
      if (to === from.machine) return h('td', { key: to, class: 'none' }, '–');
      const [glyph, tone, text, about] = wayTo(from, to);
      return h('td', { key: to, class: tone }, h('span', { class: `line ${tone}` }, icon(glyph, 16, tone), text), h('span', { class: 'small faint' }, about));
    }))))));
}

const wayList = (look) => h('div', { key: 'list', class: 'log-ways', role: 'list' }, look.machines.flatMap((from) => look.machines.filter((to) => to !== from).map(({ machine: to }) => {
  const [glyph, tone, text, about] = wayTo(from, to);
  return h('div', { key: `${from.machine} ${to}`, class: 'line log-way', role: 'listitem' }, h('span', { class: 'lines grow' }, h('span', null, `${from.machine} → ${to}`), h('span', { class: 'small faint' }, about)), h('span', { class: `line ${tone}` }, icon(glyph, 16, tone), text));
})));

// A table with more columns than the view has room for is a list too.
const isNarrowTable = (look) => isPhone() || viewWidth() < 130 * (look.machines.length + 1);

const reachPart = () => lookPart((look) => [look.notes.map(noteOf), look.machines.length > 1 && (isNarrowTable(look) ? wayList(look) : wayTable(look))]);
