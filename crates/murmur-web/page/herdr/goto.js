// Goes to any agent in any workspace, with filters by state.

const FILTERS = [['', 'a', 'all'], ['blocked', 'b', 'blocked'], ['working', 'w', 'working'], ['idle', 'i', 'idle'], ['done', 'd', 'done']];

function openGoto() {
  ui.mode = '';
  openOverlay({ kind: 'herdr-goto', view: gotoView, onkey: gotoKey, query: '', filter: '', chosen: null, focus: 'hd-goto-list' });
}

const gotoId = (one) => `${one.session} ${one.who}`;
const gotoFound = ({ query, filter }) => everyAgent().filter((one) => (!filter || one.state === filter)
  && contains(query, one.title, one.who, spaceName(allSpaces().find(({ id }) => id === one.session) || { name: '' })));

function chosenOf(overlay, found) {
  return found.find((one) => gotoId(one) === overlay.chosen) || found.find(isInFocus) || found[0];
}

function gotoView(overlay) {
  const found = gotoFound(overlay);
  const chosen = chosenOf(overlay, found);
  overlay.submit = () => chosen && goFound(chosen);
  const groups = allSpaces().map((session) => [session, found.filter((one) => one.session === session.id)]).filter(([, all]) => all.length);
  return [
    barTitle('Go to'),
    h('div', { key: 'search', class: 'line' }, grow(field('hd-goto', '/ search agents', overlay.query, (text) => {
      Object.assign(overlay, { query: text, chosen: null });
    }, { enterkeyhint: 'go' })), dim(plural(found.length, 'agent', 'agents'))),
    h('div', { key: 'filters', class: 'line hd-filters', role: 'group', 'aria-label': 'Filter by state' }, FILTERS.map(([value, , name]) => wordKey(name, () => {
      overlay.filter = value;
      draw();
    }, null, { class: overlay.filter === value ? 'on' : '', 'aria-pressed': String(overlay.filter === value) }))),
    h('div', { key: 'list', id: 'hd-goto-list', class: 'scroll hd-goto', tabindex: 0, 'aria-label': 'Agents' }, groups.map(([session, all]) => h('section', { key: session.id },
      h('h3', { class: 'line' }, mark(stateOfSpace(session)), bit('cut name', spaceName(session)), session.id === spaceId() && bit('accent', '◆')),
      all.map((one, index) => rowButton(one === chosen, { key: one.who, id: one === chosen ? 'hd-chosen' : null }, () => goFound(one), h('span', { class: 'dim', 'aria-hidden': 'true' }, index === all.length - 1 ? '└─' : '├─'), mark(one.state),
      bit('cut grow', one.title), bit('dim cut hd-where', one.who), stateWord(one.state))))),
    !found.length && h('p', { key: 'none', class: 'dim hd-pad' }, 'No matching agents')),
    chosen && h('div', { key: 'about', class: 'hd-about' }, h('p', { class: 'cut' }, oneLine(chosen.agent.activity, 200) || chosen.state), h('p', { class: 'cut dim' }, `${chosen.who} · ${oneLine(chosen.agent.folder, 200) || 'no folder'}`)),
    h('p', { key: 'keys', class: 'dim hd-hint' }, '↑↓/j/k rows · ←→ workspace · / search · a/b/w/i/d filter · enter open · esc close'),
  ];
}

function goFound(one) {
  closeOverlay();
  showAgent(one.session, one.who);
}

// Returns whether the key was used.
function gotoKey(event) {
  const { overlay } = state;
  const isSearch = isTyping();
  const found = gotoFound(overlay);
  const place = found.indexOf(found.find((one) => gotoId(one) === gotoId(chosenOf(overlay, found) || one)));
  const pick = (index) => {
    const one = found[Math.min(Math.max(index, 0), found.length - 1)];
    if (one) overlay.chosen = gotoId(one);
    draw();
    requestAnimationFrame(() => {
      const row = document.getElementById('hd-chosen');
      if (row) row.scrollIntoView({ block: 'nearest' });
    });
    return true;
  };
  const name = nameOfKey(event);
  const by = { arrowdown: 1, arrowup: -1, 'ctrl+n': 1, 'ctrl+p': -1, ...(isSearch ? {} : { j: 1, k: -1 }) }[name];
  if (by) return pick(place + by);
  if (name === 'enter' && (isSearch || document.activeElement.id === 'hd-goto-list')) {
    overlay.submit();
    return true;
  }
  if (isSearch) {
    if (name !== 'escape') return false;
    wantFocus('hd-goto-list');
    return true;
  }
  if (name === 'arrowleft' || name === 'arrowright') {
    const groups = [...new Set(found.map((one) => one.session))];
    const next = groups[groups.indexOf((found[place] || {}).session) + (name === 'arrowright' ? 1 : -1)];
    return next === undefined || pick(found.findIndex((one) => one.session === next));
  }
  if (name === '/') wantFocus('hd-goto');
  else {
    const filter = FILTERS.find(([, key]) => key === name);
    if (!filter) return false;
    [overlay.filter] = filter;
    draw();
  }
  return true;
}
