// A gauge, and the graph of one value. Both are drawn here: what they need is little.

// A clock of three quarters: the lighter track is the whole, and the number is in the
// middle, so the arc is only the picture of it.
const ARC = 2 * Math.PI * 42 * 0.75;
function gaugeArc({ share, text, tone, missing }, isOld) {
  const arc = (kind, length) => svg('circle', { class: kind, cx: 50, cy: 50, r: 42, transform: 'rotate(135 50 50)', 'stroke-dasharray': `${length.toFixed(1)} 400` });
  return h('span', { class: `gauge ${missing ? 'none' : tone || ''} ${isOld ? 'old' : ''}`, 'aria-hidden': 'true' },
    share !== undefined && svg('svg', { viewBox: '0 0 100 100' }, arc('track', ARC), share > 0 && arc('arc', ARC * Math.min(1, share / 1000))),
    h('span', { class: 'gauge-number' }, missing ? '–' : text));
}

// The gauges choose which value the graph shows.
function gaugeTabs(known, isOld) {
  const all = metricsOf(known);
  const chosen = all.find(({ id }) => id === gauges.metric) || all[0];
  const choose = (id) => {
    Object.assign(gauges, { metric: id, chosen: null });
    wantFocus(`gauge-${id}`);
  };
  const move = (event) => {
    const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (!by) return;
    event.preventDefault();
    // The page has uses of its own for these keys.
    event.stopPropagation();
    choose(all[(all.indexOf(chosen) + by + all.length) % all.length].id);
  };
  return h('div', { key: 'gauges', class: 'gauges', role: 'radiogroup', 'aria-label': 'Values of this machine', onkeydown: move }, all.map((metric) => {
    const value = metric.now(known);
    const name = metricName(metric, known);
    const isChosen = metric === chosen;
    const state = { warn: 'needs a look', bad: 'critical' }[value.tone];
    return h('button', {
      type: 'button', key: metric.id, id: `gauge-${metric.id}`, class: `gauge-tab ${isChosen ? 'selected' : ''}`, role: 'radio', 'aria-checked': String(isChosen), tabindex: isChosen ? 0 : -1,
      'aria-label': [name, value.missing || value.text, state, value.about].filter(Boolean).join(', '), onclick: () => choose(metric.id),
    }, gaugeArc(value, isOld), h('span', { class: 'lines gauge-words' }, h('span', { class: 'medium' }, name, state && h('span', { class: `small ${value.tone}` }, ` ${state}`)), h('span', { class: 'small soft two-lines' }, value.missing || value.about)));
  }));
}

const clockTime = (millis) => `${two(new Date(millis).getHours())}:${two(new Date(millis).getMinutes())}`;
const exactTime = (millis) => `${clockTime(millis)}:${two(new Date(millis).getSeconds())}`;

// A round number above the most there is, so that the axis is easy to read.
function roundTop(most) {
  const step = 10 ** Math.floor(Math.log10(Math.max(most, 1000)));
  return [1, 2, 5, 10].map((times) => times * step).find((top) => top >= most);
}

// The way of a line in a field of 1000 by 200. It is broken where the machine was away.
function lineWay(points, get, from, to, top, gap) {
  const parts = [];
  let last = null;
  for (const point of points) {
    const value = get(point);
    if (value === null || value === undefined) {
      last = null;
      continue;
    }
    const x = (1000 * (point.at - from)) / (to - from);
    const y = 200 - 200 * Math.min(1, value / top);
    if (!last || point.at - last > gap) parts.push([]);
    parts.at(-1).push([x.toFixed(1), y.toFixed(1)]);
    last = point.at;
  }
  // One value alone would not be seen.
  return parts.map((part) => (part.length > 1 ? part : [part[0], [(Number(part[0][0]) + 1).toFixed(1), part[0][1]]]));
}
const lineOf = (parts) => parts.map((part) => `M${part.map((at) => at.join(' ')).join('L')}`).join('');
const areaOf = (parts) => parts.map((part) => `M${part[0][0]} 200L${part.map((at) => at.join(' ')).join('L')}L${part.at(-1)[0]} 200Z`).join('');

function graphOf(known, isOld) {
  const metric = metricsOf(known).find(({ id }) => id === gauges.metric) || METRICS[0];
  const name = metricName(metric, known);
  const isDay = gauges.range === 'day';
  const points = isDay ? known.points || [] : known.samples.map(pointOf);
  const ranges = segmented('graph-range', [['day', null, 'Last day'], ['now', null, 'Last minutes']], gauges.range, (range) => {
    Object.assign(gauges, { range, chosen: null });
    draw();
  });
  const head = h('div', { class: 'line wraps graph-head' }, grow(h('h3', { class: 'medium' }, name)), metric.point && ranges);
  if (!metric.point) return h('div', { key: 'graph', class: 'graph' }, head, note('murmur keeps no history of this value.'));
  const told = points.filter((point) => metric.point(point) !== null && metric.point(point) !== undefined);
  if (!told.length) return h('div', { key: 'graph', class: 'graph' }, head, note(metric.now(known).missing || (isDay && !known.points ? 'Asking the machine' : 'There is no history yet. murmur adds a value each minute.')));
  const from = isDay ? Math.min(told[0].at, told.at(-1).at - HOUR) : Math.max(told.at(-1).at - 5 * MINUTE, Math.min(told[0].at, told.at(-1).at - MINUTE / 2));
  const to = told.at(-1).at;
  const seen = told.filter(({ at: time }) => time >= from);
  const most = Math.max(...seen.map((point) => Math.max(metric.point(point), metric.second ? metric.second(point) : 0)));
  const top = metric.top ? metric.top(known) : roundTop(most);
  const limit = metric.limit && metric.limit(known);
  const chosen = seen.find(({ at: when }) => when === gauges.chosen) || null;
  const gap = isDay ? 4 * MINUTE : 15000;
  const first = lineWay(seen, metric.point, from, to, top, gap);
  const second = metric.second && lineWay(seen, metric.second, from, to, top, gap);
  const words = (point) => (metric.second ? `${metric.names[0]} ${metric.word(metric.point(point))}, ${metric.names[1].toLowerCase()} ${metric.word(metric.second(point))}` : metric.word(metric.point(point)));
  const read = chosen || seen.at(-1);
  const time = isDay ? clockTime : exactTime;
  const choose = (value) => {
    gauges.chosen = value;
    draw();
  };
  const place = (event) => {
    const { left, width } = event.currentTarget.getBoundingClientRect();
    const at = from + ((to - from) * (event.clientX - left)) / width;
    let near = 0;
    seen.forEach((point, index) => { if (Math.abs(point.at - at) < Math.abs(seen[near].at - at)) near = index; });
    choose(seen[near].at);
  };
  return h('div', { key: 'graph', class: `graph ${isOld ? 'old' : ''}` }, head,
    h('p', { class: 'line graph-value' }, h('span', { class: 'strong' }, words(read)), faint(chosen ? time(read.at) : `Now, ${time(read.at)}`)),
    metric.second && h('p', { class: 'line small soft' }, metric.names.map((which, index) => h('span', { class: 'line key-line' }, h('span', { class: `key-mark ${index ? 'second' : ''}`, 'aria-hidden': 'true' }), which))),
    h('div', { class: 'graph-field', onpointermove: place, onpointerdown: place, onpointerleave: (event) => { if (event.pointerType === 'mouse') choose(null); } },
      svg('svg', { viewBox: '0 0 1000 200', preserveAspectRatio: 'none', 'aria-hidden': 'true' },
        svg('path', { class: 'area', d: areaOf(first) }), limit && svg('path', { class: 'limit', d: `M0 ${(200 - (200 * limit.at) / top).toFixed(1)}H1000` }),
        second && svg('path', { class: 'way second', d: lineOf(second) }), svg('path', { class: 'way', d: lineOf(first) }),
        chosen && svg('path', { class: 'reads', d: `M${((1000 * (chosen.at - from)) / (to - from)).toFixed(1)} 0V200` })),
      h('input', {
        type: 'range', id: 'graph-reader', min: 0, max: seen.length - 1, step: 1, value: chosen ? seen.indexOf(chosen) : seen.length - 1,
        'aria-label': `${name} over time`, 'aria-valuetext': `${time(read.at)}: ${words(read)}`, oninput: (event) => choose(seen[Number(event.target.value)].at),
      })),
    h('p', { class: 'line small soft graph-ends', 'aria-hidden': 'true' }, h('span', { class: 'grow' }, time(from)), h('span', null, `0 to ${metric.word(top)}`), h('span', { class: 'grow ends-at' }, time(to))),
    limit && h('p', { class: 'line small soft' }, h('span', { class: 'key-mark limit', 'aria-hidden': 'true' }), limit.text));
}
