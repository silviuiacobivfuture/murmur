// What is around the panes: the sidebar, the tabs and the bar of a mode.

function sidebarView() {
  const phone = isSmall();
  const isSlim = !phone && !ui.hasSidebar;
  const part = (share) => (phone ? {} : { flex: `${share} 1 0` });
  const border = (kind, name) => !phone && h('div', { key: kind, class: `hd-${kind}`, 'data-drag': kind, role: 'separator', 'aria-label': name });
  return h('nav', { key: 'side', class: `hd-side ${isSlim ? 'slim' : ''}`, 'aria-label': 'Workspaces and agents' },
    phone && h('div', { key: 'switch', class: 'hd-title line' }, bit('grow strong', ' switch'), wordKey('× close', toggleSidebar)),
    h('div', { key: 'spaces', class: 'hd-list scroll', css: part(ui.share) }, h('div', { class: 'line hd-heading' }, h('h2', { class: 'grow' }, ' spaces'), servedBy(true)), connection(), allSpaces().map(spaceRow)),
    h('div', { key: 'new', class: 'line' }, wordKey('new', newSpace, 'New workspace'), bit('grow'), menuKeyFor('murmur', globalMenu, 'menu')),
    isSlim && wordKey('»', toggleSidebar, 'Show the sidebar'),
    !isSlim && [
      border('divide', 'Border between workspaces and agents'),
      phone && tabRows(), agentsPart(part(1 - ui.share)), viewsPart(), border('edge', 'Border of the sidebar'),
    ]);
}

// A row with two lines and a menu.
const placeRow = (key, isNow, kind, name, run, menu, ...kids) => h('div', { key, class: `hd-space ${isNow ? 'now' : ''}`, ...kind },
  rowButton(isNow, { 'aria-label': name }, run, ...kids), menuKeyFor(name, menu));

function spaceRow(room, index) {
  const { id, waiting } = room;
  const name = spaceName(room);
  const whose = markOf(room);
  const about = whose || (room.machines ? onlineOf(room) : plural(machines().length, 'machine', 'machines'));
  const current = stateOfSpace(room);
  return placeRow(id, id === (ui.aim || spaceId()), { 'data-space': id }, `workspace ${index + 1}, ${name}, ${about}, ${current}`, () => goSpace(id), () => spaceMenu(room),
    dim(index + 1), bit('lines grow', bit('line', bit('cut name', name), mark(current), waiting > 0 && bit('blocked', waiting)), bit(`cut ${whose ? 'guest' : 'about'}`, about)));
}

// On a phone the tabs are part of the list.
const tabRows = () => h('div', { key: 'tabs', class: 'hd-list' }, h('h2', { class: 'hd-heading' }, ' tabs'),
  space().tabs.map((tab, index) => placeRow(tab.root.id, index === space().tab, null, `tab ${tabLabel(tab, index)}`, () => goTab(index), () => tabMenu(index),
    bit('lines grow', bit('cut name', tabLabel(tab, index)), bit('cut dim', paneNames(tab))))),
  wordKey('new tab', () => addTab()));

const paneNames = (tab) => panesOf(tab.root).map(paneTitle).join(' · ');

function agentsPart(css) {
  const agents = everyAgent();
  const sort = () => {
    ui.sort = ui.sort === 'priority' ? 'grouped' : 'priority';
    draw();
  };
  return h('div', { key: 'agents', class: 'hd-list scroll', css },
    h('div', { class: 'line hd-heading' }, h('h2', { class: 'grow' }, ' agents'), wordKey(ui.sort, sort, `Sorted: ${ui.sort}. Change it`)),
    (ui.sort === 'priority' ? byPriority(agents) : agents).map(agentLine),
    !agents.length && h('p', { class: 'dim hd-pad' }, state.status ? 'no agents' : 'connecting'));
}

// The name of a view, and how much it has for the Human.
function viewCells(view) {
  const [count, what, tone] = countOf(view);
  return [bit('cut name grow', nameOfView(view)), count > 0 && bit(tone === 'urgent' ? 'blocked' : 'done', `${count} ${what}`)];
}

// The ways to the views, as the navigation of the page has them.
function viewsPart() {
  const turn = () => {
    ui.hasViews = !ui.hasViews;
    draw();
  };
  const now = live.pane && paneNow() === live.pane && tabOf(state.view);
  return h('div', { key: 'views', class: 'hd-list hd-views' },
    h('div', { class: 'line hd-heading' }, h('h2', { class: 'grow' }, ' views'), wordKey(ui.hasViews ? 'hide' : 'show', turn, `${ui.hasViews ? 'Hide' : 'Show'} the views`)),
    ui.hasViews && VIEWS.map(([view]) => rowButton(now === view, { key: view, 'aria-label': countedView(view) }, () => openTab(view), viewCells(view))));
}

function agentLine(one) {
  const { room, who, title, state: current } = one;
  const place = placeOfAgent(room, one.machine, one.name);
  const at = placeOfName(who, false, entryRoom(room));
  const about = [spaceName(allSpaces().find(({ id }) => id === room)), place && tabLabel(ui.spaces.get(room).tabs[place.index], place.index)].filter(Boolean).join(' · ');
  return rowButton(isInFocus(one), {
    // Its own menu, and it can be taken to another room.
    key: `${room} ${who}`, 'data-drop': room === spaceId() ? who : null, 'aria-label': `${title}, ${who}, ${current}, ${about}`, 'data-tip': `${title}\n${who}\n${oneLine(one.agent.activity, 200)}`,
  }, () => showAgent(room, who), mark(current),
  bit('lines grow', bit('line', bit('cut name grow', title), stateWord(current)), bit('line', at && placeMark(at), bit(`cut ${one.human ? 'guest' : 'dim'}`, about))));
}

// The way out is always there, so that nobody has to know a key for it.
const exitKey = () => wordKey('× exit', () => setLayout('murmur'), 'Back to murmur', { key: 'exit', class: 'hd-exit', 'data-tip': 'Ctrl+B, then Q' });

function tabBar() {
  const { tabs, tab: now } = space();
  const waiting = blocking().length;
  const arrow = (sign, by, name) => ui.isOver && wordKey(sign, () => document.getElementById('hd-tabs').scrollBy({ left: by * 160 }), name);
  return h('div', { key: 'tabs', class: 'hd-tabbar' },
    !ui.hasSidebar && waiting > 0 && wordKey('●', openWaiting, `${waiting} waiting for you`, { key: 'waits', class: 'blocked' }),
    arrow('<', -1, 'Earlier tabs'),
    h('div', { id: 'hd-tabs', class: 'hd-tabs', role: 'group', 'aria-label': 'Tabs' }, tabs.map((tab, index) => h('button', {
      key: tab.root.id, type: 'button', class: `hd-tab ${index === now ? 'now' : ''} ${tab.name ? 'strong' : ''}`, 'data-tab': index, 'aria-current': index === now ? 'true' : null,
      'aria-label': `Tab ${tabLabel(tab, index)}`, 'data-tip': paneNames(tab), onclick: () => goTab(index),
    }, `${tabLabel(tab, index)}${tab.zoom ? ' Z' : ''}`)),
    wordKey('+', () => addTab(), 'New tab', { key: 'add' })),
    arrow('>', 1, 'Later tabs'), exitKey());
}

function phoneBar() {
  const agents = agentsOf(spaceId());
  const panes = panesNow();
  const room = allSpaces().find(({ id }) => id === spaceId());
  const count = (name) => agents.filter((one) => one.state === name).length;
  const about = ['blocked', 'done', 'working'].filter(count).map((name) => `${count(name)} ${name}`).join(' · ') || (agents.length ? 'all idle' : 'no agents');
  const step = (by, sign, name) => panes.length > 1 && wordKey(sign, () => cyclePane(by), name);
  const waiting = blocking().length;
  return h('header', { key: 'phone', class: 'hd-phone' },
    bit('lines grow', bit('cut', mark(stateOfSpace(room)), ' ', h('b', null, spaceName(room)), dim(`  tab ${tabLabel(tabNow(), space().tab)} · ${panes.indexOf(paneNow()) + 1}/${panes.length}`)),
      bit(`cut ${count('blocked') ? 'blocked' : 'dim'}`, about)),
    step(-1, '‹', 'Pane before'), step(1, '›', 'Next pane'),
    wordKey(waiting ? '● switch' : 'switch', toggleSidebar, `Switch workspace, tab or agent. ${waiting} waiting for you`, { class: waiting ? 'blocked' : '' }), exitKey());
}

const BARS = {
  prefix: 'esc cancel, q exit herdr, w workspace nav, g goto, a find anything, m views, v split right, - split down, ? keybinds',
  navigate: 'esc back, ↑/↓ workspace, enter open, tab pane, ? keybinds',
  resize: 'h/l width, j/k height, esc done',
  copy: 'j/k line, ctrl+d/u page, g/G start and end, esc done',
};

const modeBar = () => ui.mode && h('p', { key: 'mode', class: `hd-mode ${ui.mode}`, role: 'status' }, h('b', null, ` ${ui.mode.toUpperCase()} `),
  BARS[ui.mode].split(', ').map((text) => bit('', bit('accent', text.split(' ')[0]), text.slice(text.indexOf(' ')))));

// What waits and has no pane that could show it.
const strayBar = () => strays().slice(0, 3).map((entry) => h('div', { key: `stray ${keyOf(entry)}`, class: 'hd-stray line' }, mark('blocked'),
  bit('cut grow', titleOfWaiting(entry)), button('Look at it', () => openEntry(entry), { small: true })));
