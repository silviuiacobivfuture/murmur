// How each own machine is, in words and with four lines for the last hour or day.

const TONES = { info: ['CHECK_CIRCLE', 'good'], detail: ['CHECK_CIRCLE', 'good'], warning: ['WARNING', 'warn'], error: ['X_CIRCLE', 'bad'] };
const spanBetween = ({ from, until }, end) => `${timeOf(from)} to ${until >= end ? 'now' : timeOf(until)}`;

// The marked times as words, for who does not see them.
function gapLines({ gaps = [] }, look) {
  const words = (isAway) => gaps.filter(({ away }) => away === isAway).map((gap) => spanBetween(gap, look.until)).join(', ');
  const [away, unknown] = [words(true), words(false)];
  return (away || unknown) && h('p', { class: 'small faint' }, away && h('span', { class: 'log-key away' }, `Away: ${away}. `), unknown && h('span', { class: 'log-key unknown' }, `Not known: ${unknown}.`));
}

function goneState(machine) {
  const { away } = machine;
  return `${away ? `Away since ${timeOf(away)}. ` : ''}${machine.says}`;
}

function machinePart(machine, look) {
  const { machine: name, why, signs } = machine;
  const isAway = isTold(machine.away);
  const [glyph, tone] = isAway ? ['WIFI_SLASH', machine.level === 'info' ? 'faint' : 'bad'] : TONES[machine.level] || TONES.info;
  const isHere = machines().some((other) => other.name === name);
  const points = { ...machine, points: machine.points || [] };
  return h('section', { key: name, class: 'log-card', 'aria-label': name },
    h('div', { class: 'line wraps' }, h('h2', { class: 'heading' }, name), look.machines[0] === machine && faint('This machine'), h('span', { class: 'grow' }), isHere && button('Open', () => openMachine(name), { small: true, look: 'bare', 'aria-label': `Open ${name}` })),
    h('p', { class: 'line log-says' }, icon(glyph, 18, tone), h('span', null, isAway ? goneState(machine) : machine.says)),
    why && h('div', { class: 'lines small soft' }, h('p', null, h('b', null, 'What to do: '), withCode(why.next)), (why.facts || []).length > 0 && h('ul', { class: 'log-facts' }, why.facts.map((fact) => h('li', { key: fact }, fact)))),
    signs && machine.is_old && h('p', { class: 'small warn' }, `The values are its last signs, from ${timeOf(machine.at)}.`),
    !signs && !points.points.length ? note('There are no values of this machine yet.')
      : h('div', { class: 'log-lines' }, linesOf(points).map((one) => smallLine(points, one, look))),
    gapLines(machine, look));
}

// Both tabs show the same answer, and so the same words where there is none.
function lookPart(then) {
  const { look, lookFailure: failure } = logs;
  if (failure && failure.code === LOCKED) return lockedPart();
  if (!look) return failure ? failedPart(failure, readLook) : waitFor('Asking the machines');
  return [
    failure && h('div', { key: 'old', class: 'lines', role: 'alert' }, h('p', { class: 'warn' }, `This is from ${timeOf(look.until)}. The newest answer did not come.`), failureLines(failure)),
    then(look),
  ];
}

const machinesPart = () => [
  segmented('log-range', [['hour', null, 'Last hour'], ['day', null, 'Last day']], logs.day ? 'day' : 'hour', (range) => {
    Object.assign(logs, { day: range === 'day', look: null, lookFailure: null, looked: 0, isLooking: false });
    draw();
  }),
  lookPart((look) => look.machines.map((machine) => machinePart(machine, look))),
];
