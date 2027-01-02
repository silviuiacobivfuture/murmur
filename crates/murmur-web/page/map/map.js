// The live map on the page of the rooms: the machines of the shown room, their agents and who talks to
// whom, and below it the other rooms. Nothing moves until something happens.

const openedGroups = new Set();
// Which agent has the one stop for Tab, and what was drawn last, for the arrow keys.
const marked = { who: null, cells: new Map() };
// The last message of each pair that was seen, to notice a new one.
const heard = { room: null, pairs: new Map() };

function mapPart(width) {
  const all = rooms();
  const waiting = waitingAgents();
  return [shownMap(width, waiting), moveLines(), all.length > 1 && otherRooms(all.filter((room) => !room.is_shown), waiting)];
}

function shownMap(width, waiting) {
  const talks = talksNow();
  const shown = shownIn(state.status);
  const name = state.status.room;
  const known = machines().map((machine) => ({ machine, agents: machine.agents.map((agent) => agentFacts(machine, agent, waiting, talks)).sort((a, b) => b.isLead - a.isLead) }));
  const everybody = known.flatMap(({ agents }) => agents);
  if (!everybody.length && isGuided()) return null;
  const hides = everybody.length > MANY();
  const groups = known.map(({ machine, agents }) => {
    const id = hex(machine.id);
    const quiet = hides && !openedGroups.has(id) ? agents.filter(({ isQuiet }) => isQuiet) : [];
    const isFolded = quiet.length > 1;
    const cells = (isFolded ? agents.filter((one) => !quiet.includes(one)) : agents).map(({ to }) => to);
    if (isFolded || (hides && openedGroups.has(id))) cells.push(`fold ${id}`);
    return { id, machine, agents, quiet: isFolded ? quiet : [], cells };
  });
  const drawn = placeMap(groups, width, textScale());
  marked.cells = drawn.cells;
  if (!drawn.cells.has(marked.who)) marked.who = [...drawn.cells.keys()][0] || null;
  const mark = shown && markOf(shown);
  const counts = countsOf(everybody);
  return h('section', { key: 'map', class: 'section' },
    h('div', { class: 'line part' }, grow(heading(isNarrow() ? 'Agents' : `Agents in ${name}`), !isNarrow() && mark && word(mark, 'small guest')), button('Open the room', () => openRoom(), { blocked: blocked() })),
    counts.length > 0 && h('p', { class: 'map-counts' }, counts.map(([is, glyph, count, many, one]) => h('span', { key: is, class: `badge is-${is}` }, icon(glyph, 14, 'own'), `${count} ${count === 1 ? one : many}`))),
    h('div', {
      class: `map ${drawn.isList ? 'is-list' : ''}`, role: 'group', 'aria-label': `The agents of ${name}. The arrow keys go from one to another`, css: { height: `${Math.ceil(drawn.height)}px` }, onkeydown: stepMap,
    }, waysOf(talks, drawn), groups.map((group, index) => [machineHead(group, drawn.heads[index]),
      group.agents.filter(({ to }) => drawn.cells.has(to)).map((one) => agentCell(one, drawn.cells.get(one.to))),
      drawn.cells.has(`fold ${group.id}`) && foldCell(group, drawn.cells.get(`fold ${group.id}`))])),
    !everybody.length ? explainMissing({}) : machines().filter((machine) => !machine.is_foreign && !machine.agents.length)
      .map((machine) => h('div', { key: `empty ${machine.name}`, class: 'joining' }, h('p', { class: 'medium' }, `No agent on ${machine.name}`), beginAgent(machine))));
}

const boxOf = ({ x, y, w, h: tall }) => ({ left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${tall}px` });

function machineHead({ id, machine, agents }, box) {
  const { name, online, is_this: isThis } = machine;
  const about = [!online && 'Offline', !agents.length && 'No agent'].filter(Boolean).join(' · ');
  const sign = [name, online, isThis, otherOf(machine), about, Object.values(box).join()].join('|');
  return part('button', `machine ${id}`, sign, () => h('button', { key: `machine ${id}`, type: 'button', class: `map-machine ${online ? '' : 'is-off'}`, css: boxOf(box), 'aria-label': [`Machine ${name}`, otherOf(machine) && `of ${otherOf(machine)}`, about].filter(Boolean).join(', '), onclick: () => openMachine(name) },
    icon(online ? (isThis ? 'DESKTOP' : 'LAPTOP') : 'WIFI_SLASH', 18), word(name, 'medium'), otherOf(machine) && word(`of ${otherOf(machine)}`, 'small guest'), about && faint(about)));
}

function agentCell(one, box) {
  const { to, title, is, words, icon: glyph, isLead: leads, subagents } = one;
  const helpers = subagents > 0 && plural(subagents, 'subagent', 'subagents');
  const place = Object.values(box).join();
  const sign = [to, title, is, words, glyph, leads, subagents, place, marked.who === to, state.drag.target === to].join('|');
  return part('button', to, sign, () => h('button', {
    key: to, id: `map ${to}`, type: 'button', class: `map-agent is-${is} ${state.drag.target === to ? 'target' : ''}`, 'data-drop': to, 'data-item': '', css: boxOf(box), tabindex: marked.who === to ? 0 : -1,
    'aria-label': [title, to, leads && 'lead', WORDS.find(([name]) => name === is)[4], words, helpers].filter(Boolean).join(', '),
    'data-tip': [to, words, helpers, 'Drag it into another room, or press M'].filter(Boolean).join('\n'), onclick: () => openAgent(to), onfocus: () => { marked.who = to; },
  }, h('span', { class: 'map-mark' }, icon(glyph, 18, 'own')),
  h('span', { class: 'lines grow' }, h('span', { class: 'line' }, word(title, 'medium'), leads && icon('CROWN', 14, 'lead'), helpers && h('span', { class: 'map-helpers' }, icon('TREE_STRUCTURE', 14, 'own'), String(subagents))),
    word(words, 'small map-say'))));
}

// Agents that do nothing, if there are many.
function foldCell({ id, machine, quiet }, box) {
  const isOpen = openedGroups.has(id);
  const label = isOpen ? 'Show fewer' : countsOf(quiet).map(([, , count, many]) => `${count} ${many}`).join(', ');
  const key = `fold ${id}`;
  return h('button', {
    key, id: `map ${key}`, type: 'button', class: 'map-agent is-fold', 'data-item': '', css: boxOf(box), tabindex: marked.who === key ? 0 : -1, 'aria-expanded': String(isOpen), 'aria-label': `${label} on ${machine.name}`,
    onfocus: () => { marked.who = key; },
    onclick: () => {
      if (!openedGroups.delete(id)) openedGroups.add(id);
      draw();
    },
  }, h('span', { class: 'map-mark' }, icon('ROBOT', 18, 'own')), h('span', { class: 'lines grow' }, word(label, 'medium'), !isOpen && word('Show them', 'small map-say')));
}

// The lines, and the dot that runs along one when its message comes.
function waysOf(talks, { cells, height }) {
  const shown = talks.filter(({ from, to }) => cells.has(from) && cells.has(to));
  listenTo(shown);
  const ways = shown.map(({ pair, from, to, waits }, lane) => ({ pair, waits, corners: wayBetween(cells.get(from), cells.get(to), lane) }));
  return part('svg', 'ways', JSON.stringify([ways, height]), () => svg('svg', { key: 'ways', class: 'map-ways', 'aria-hidden': 'true', width: '100%', height: Math.ceil(height) }, ways.map(({ pair, waits, corners }) => {
    const [x, y] = corners.at(-1);
    return svg('g', { key: pair, class: waits ? 'waits-here' : '' }, svg('path', { 'data-way': pair, d: pathOf(corners) }), svg('path', { class: 'tip', d: `M${x - 7} ${y - 4.5}L${x + 1} ${y}L${x - 7} ${y + 4.5}Z` }));
  }), svg('g', { key: 'dots', id: 'map-dots', 'data-kept': '' })));
}

function listenTo(talks) {
  const isNew = heard.room !== here.id || !log.loaded;
  const before = heard.pairs;
  Object.assign(heard, { room: log.loaded ? here.id : null, pairs: new Map(talks.map(({ pair, key }) => [pair, key])) });
  if (isNew || document.hidden || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  const fresh = talks.filter(({ pair, key, at: time }) => before.get(pair) !== key && now() - time < MINUTE);
  if (fresh.length) requestAnimationFrame(() => fresh.forEach(({ pair }) => runDot(pair)));
}

const DOT_LASTS = 1100;
function runDot(pair) {
  const find = () => document.querySelector(`[data-way="${CSS.escape(pair)}"]`);
  const dots = document.getElementById('map-dots');
  if (!find() || !dots) return;
  const dot = svg('circle', { r: 5 });
  const began = performance.now();
  const step = () => {
    const way = find();
    const share = (performance.now() - began) / DOT_LASTS;
    if (!way || share >= 1 || document.hidden || !dots.isConnected) return dot.remove();
    const { x, y } = way.getPointAtLength(way.getTotalLength() * (share < 0.5 ? 2 * share * share : 1 - 2 * (1 - share) ** 2));
    dot.setAttribute('cx', x);
    dot.setAttribute('cy', y);
    if (!dot.isConnected) dots.append(dot);
    return requestAnimationFrame(step);
  };
  step();
}

function stepMap(event) {
  const by = isPlain(event) && { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowDown: [0, 1], ArrowUp: [0, -1] }[event.key];
  const id = document.activeElement.id;
  if (!by || !id.startsWith('map ')) return;
  const next = nextIn(marked.cells, id.slice(4), by);
  if (!next) return;
  event.preventDefault();
  event.stopPropagation();
  const element = document.getElementById(`map ${next}`);
  element.focus({ focusVisible: true });
  element.scrollIntoView({ block: 'nearest' });
}

// The other rooms, each with a mark for every agent. A press shows it here.
const MAX_MARKS = 12;
const otherRooms = (all, waiting) => section('rooms', all.length > 1 ? 'Other rooms' : 'Other room', null, h('div', { class: 'map-rooms' }, all.map((room) => roomTile(room, waiting))));

function roomTile(room, waiting) {
  const { id, name, waiting: open } = room;
  const all = membersOf(room, waiting);
  const mark = markOf(room);
  const counts = all ? countsOf(all).map(([, , count, many, one]) => `${count} ${count === 1 ? one : many}`) : [];
  if (open && !(all || []).some(({ is }) => is === 'waits')) counts.unshift(`${open} waiting for you`);
  const answers = newAnswers().filter((entry) => entry.room === id).length;
  const about = [...(all && !all.length ? ['No agent'] : counts), answers && plural(answers, 'new answer', 'new answers')].filter(Boolean).join(' · ') || onlineOf(room);
  const marks = [...(all || [])].sort((a, b) => WORDS.findIndex(([is]) => is === a.is) - WORDS.findIndex(([is]) => is === b.is));
  const sign = [name, mark, about, onlineOf(room), whyNotGo(id), marks.map(({ to, is }) => `${to} ${is}`)].join('|');
  return part('button', id, sign, () => homeRow(id, { key: id, class: 'row bleed map-room', 'data-room': id, name: [`Room ${name}`, mark, about, onlineOf(room)].filter(Boolean).join(', '), tip: onlineOf(room) }, () => goTo({ room: id, view: 'Home' }),
    icon('STACK', 20, mark ? 'guest' : 'plain'),
    h('span', { class: 'lines grow' }, h('span', { class: 'line' }, word(name, 'medium'), mark && word(mark, 'small guest whose-mark')), h('span', { class: 'small soft' }, about),
      marks.length > 0 && h('span', { class: 'map-marks', 'aria-hidden': 'true' }, marks.slice(0, MAX_MARKS).map(({ to, is }) => h('span', { key: to, class: `map-dot is-${is}` }, icon(WORDS.find(([other]) => other === is)[1], 12, 'own'))),
        marks.length > MAX_MARKS && h('span', { class: 'small soft' }, `+${marks.length - MAX_MARKS}`)))));
}
