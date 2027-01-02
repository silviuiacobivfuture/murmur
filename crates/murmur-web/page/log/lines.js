// The small lines of a machine, drawn without a library. A time without signs is marked.

const LINE_W = 200;
const LINE_H = 46;

// Parts of a line between the times without signs, in a field of 200 by 46.
function partsOfLine(points, gaps, get, { from, until }) {
  const parts = [[]];
  let last = null;
  for (const point of points) {
    const value = get(point);
    const isCut = last !== null && gaps.some((gap) => gap.from >= last - 1 && gap.until <= point.at + 1);
    if (isCut || value === null || value === undefined) parts.push([]);
    if (value !== null && value !== undefined) parts.at(-1).push([(LINE_W * (point.at - from)) / (until - from), LINE_H - 2 - ((LINE_H - 4) * Math.min(1000, Math.max(0, value))) / 1000]);
    last = point.at;
  }
  return parts.filter((part) => part.length);
}

const wayOf = (parts) => parts.map((part) => (part.length > 1 ? part : [part[0], [part[0][0] + 1, part[0][1]]])).map((part) => `M${part.map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join('L')}`).join('');

const LINES = [
  { id: 'cpu', name: 'Processor', get: (one) => one.cpu, word: percentOf, isHigh: () => false },
  { id: 'memory', name: 'Memory', get: (one) => one.memory, word: percentOf, isHigh: (value) => value >= 900 },
  { id: 'disk', name: 'Disk', get: (one) => one.disk, word: percentOf, isHigh: (value) => value >= 900 },
  { id: 'heat', name: 'Heat', get: (one) => one.heat, word: degrees, isHigh: (value, signs) => Boolean(signs && signs.too_hot) },
  { id: 'battery', name: 'Battery', get: (one) => (one.battery === undefined || one.battery === null ? null : one.battery * 10), word: percentOf, isHigh: (value) => value <= 150 },
];
const isTold = (value) => value !== null && value !== undefined;

// Three lines that each machine has, and its battery while it uses that, or else its heat.
function linesOf(machine) {
  const has = ({ get }) => isTold(machine.signs && get(machine.signs)) || machine.points.some((point) => isTold(get(point)));
  const [cpu, memory, disk, heat, battery] = LINES;
  return [cpu, memory, disk, isTold(machine.signs && battery.get(machine.signs)) || !has(heat) ? battery : heat];
}

function smallLine(machine, line, look) {
  const { points = [], gaps = [], signs } = machine;
  const value = signs ? line.get(signs) : null;
  const isHigh = isTold(value) && line.isHigh(value, signs);
  const told = points.map(line.get).filter(isTold);
  const isBattery = line.id === 'battery' && !told.length && !isTold(value);
  const text = isTold(value) ? line.word(value) : NOT_KNOWN;
  const at = (time) => (LINE_W * (Math.min(look.until, Math.max(look.from, time)) - look.from)) / (look.until - look.from);
  const says = told.length ? `${line.name}, ${text}. Lowest ${line.word(Math.min(...told))}, highest ${line.word(Math.max(...told))}.` : `${line.name}, ${text}`;
  return h('div', { key: line.id, class: `log-line ${isHigh ? 'high' : ''}` },
    h('p', { class: 'line small' }, h('span', { class: 'faint grow' }, isBattery ? 'Heat or battery' : line.name), h('span', { class: `medium ${isHigh ? 'warn' : ''}` }, text)),
    svg('svg', { viewBox: `0 0 ${LINE_W} ${LINE_H}`, preserveAspectRatio: 'none', role: 'img', 'aria-label': says },
      gaps.map(({ from, until, away }) => svg('rect', { class: away ? 'away' : 'unknown', x: at(from).toFixed(1), y: 0, width: Math.max(0.5, at(until) - at(from)).toFixed(1), height: LINE_H })),
      told.length > 0 && svg('path', { class: 'way', d: wayOf(partsOfLine(points, gaps, line.get, look)) })));
}
