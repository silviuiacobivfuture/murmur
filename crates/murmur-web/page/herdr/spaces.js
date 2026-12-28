// What is arranged: a workspace for each session, its tabs and their panes. It
// is kept in this browser. Closing any of it ends nothing.

const KEPT = 'murmur-herdr';
const SIDEBAR = { least: 18, usual: 26, most: 36 };

const newPrefs = () => ({
  // As wide as so many letters.
  width: SIDEBAR.usual,
  hasSidebar: true,
  // How much of the sidebar the workspaces get.
  share: 0.5,
  // How states are drawn: dots or symbols.
  marks: 'dots',
  // How the agents are sorted: grouped by workspace, or by priority.
  sort: 'grouped',
});

const ui = {
  ...newPrefs(),
  // By session.
  spaces: new Map(),
  // Which keys count: '', prefix, navigate, resize or copy.
  mode: '',
  // The workspace that is chosen while navigating.
  aim: null,
  menu: null,
  // Whether the sidebar covers a phone.
  drawer: false,
  // An agent to show once its session is here: { session, who }.
  want: null,
  // Whether the tabs need arrows.
  isOver: false,
  // Only a text or a size changed, so the agents need no new drawing.
  isLight: false,
  used: Date.now(),
};

let storedText = '';

function recallSpaces() {
  lastNode = 0;
  Object.assign(ui, newPrefs());
  ui.spaces.clear();
  try {
    storedText = localStorage.getItem(KEPT) || '';
    const kept = JSON.parse(storedText || '{}');
    const width = Number(kept.width);
    if (width >= SIDEBAR.least && width <= SIDEBAR.most) ui.width = width;
    ui.hasSidebar = kept.hasSidebar !== false;
    ui.share = inBounds(kept.share);
    if (kept.marks === 'symbols') ui.marks = kept.marks;
    if (kept.sort === 'priority') ui.sort = kept.sort;
    for (const [session, space] of Object.entries(kept.spaces || {})) {
      const tabs = (Array.isArray(space.tabs) ? space.tabs : []).slice(0, 40).map(checkedTab).filter(Boolean);
      const tab = Math.min(Math.max(Math.trunc(Number(space.tab)) || 0, 0), Math.max(tabs.length - 1, 0));
      ui.spaces.set(session, { label: shortName(space.label), tab, tabs });
    }
  } catch {
    // Damaged, or storage is not allowed.
  }
}

const shortName = (text) => (typeof text === 'string' ? oneLine(text, 60).trim() : '');

function checkedTab(tab) {
  let focus = null;
  let left = MOST_PANES;
  const check = (node, depth) => {
    if (!node || typeof node !== 'object' || depth > MOST_PANES || left <= 0) return null;
    if (Array.isArray(node.kids)) {
      const kids = node.kids.slice(0, 2).map((kid) => check(kid, depth + 1)).filter(Boolean);
      if (kids.length < 2) return kids[0] || null;
      return { id: nodeId(), split: node.split === 'down' ? 'down' : 'right', ratio: inBounds(node.ratio), kids };
    }
    left -= 1;
    const isNamed = typeof node.machine === 'string' && typeof node.agent === 'string';
    const pane = newPane(isNamed ? node.machine : null, isNamed ? node.agent : null, shortName(node.name));
    if (node.id === tab.focus) focus = pane.id;
    return pane;
  };
  const root = tab && check(tab.root, 0);
  return root && { name: shortName(tab.name), root, focus: focus || panesOf(root)[0].id, zoom: tab.zoom === true };
}

function keepSpaces() {
  const known = new Set(sessions().map(({ id }) => id));
  for (const id of ui.spaces.keys()) if (known.size && !known.has(id)) ui.spaces.delete(id);
  const { width, hasSidebar, share, marks, sort } = ui;
  const text = JSON.stringify({ width, hasSidebar, share, marks, sort, spaces: Object.fromEntries(ui.spaces) });
  if (text === storedText) return;
  storedText = text;
  try {
    localStorage.setItem(KEPT, text);
  } catch {
    // It still applies until the page is closed.
  }
}

// The sessions. With only one the status names none.
function allSpaces() {
  if (sessions().length) return sessions();
  return state.status && state.status.session ? [{ id: here.id || 'only', name: state.status.session, is_shown: true, is_own: true, waiting: 0 }] : [];
}
const spaceId = () => here.id || 'only';
const spaceName = (session) => (ui.spaces.get(session.id) || {}).label || session.name;

const newTabOf = (pane = newPane()) => ({ name: '', root: pane, focus: pane.id, zoom: false });

// The arrangement of the shown session. At first it has the agent that matters most.
function space() {
  const id = spaceId();
  if (!ui.spaces.has(id)) ui.spaces.set(id, { label: '', tab: 0, tabs: [] });
  const found = ui.spaces.get(id);
  if (!found.tabs.length) {
    found.tabs.push(newTabOf());
    found.isFresh = true;
  }
  const [first] = found.isFresh ? byPriority(agentsOf(id)) : [];
  if (first) {
    found.isFresh = false;
    Object.assign(panesOf(found.tabs[0].root)[0], { machine: first.machine, agent: first.name });
  }
  found.tab = Math.min(found.tab, found.tabs.length - 1);
  return found;
}
const tabNow = () => {
  const { tabs, tab } = space();
  return tabs[tab];
};
const panesNow = () => panesOf(tabNow().root);
const paneAt = (id) => paneIn(tabNow().root, id);
const isInFocus = (one) => one.session === spaceId() && one.machine === paneNow().machine && one.name === paneNow().agent;
const paneNow = () => paneAt(tabNow().focus) || panesNow()[0];
const tabLabel = (tab, index) => tab.name || `${index + 1}`;
// Those that can be seen: a phone, and a zoomed tab, show one.
const isSingle = () => isPhone() || tabNow().zoom || panesNow().length === 1;
const visiblePanes = () => (isSingle() ? [paneNow()] : panesNow());

// Who is in a pane, also after a new name, or null.
function whoIn(pane) {
  if (!pane.agent) return null;
  const machine = machineById(pane.machine);
  return currentAddress(pane.machine, { agent: pane.agent, machine: machine ? machine.name : 'gone' });
}

// Panes keep their agent when it gets another name.
function followAgents() {
  for (const pane of space().tabs.flatMap(({ root }) => panesOf(root))) {
    const who = whoIn(pane);
    if (who) pane.agent = address(who).agent;
  }
}

const paneTitle = (pane) => pane.name || (pane.agent ? titleOf(whoIn(pane)) : 'empty');

// Where an agent of a session is shown: the tab and the pane, or null.
function placeOfAgent(session, machine, agent) {
  const { tabs = [], tab: now = 0 } = ui.spaces.get(session) || {};
  const order = [now, ...tabs.keys()];
  for (const index of order) {
    const pane = tabs[index] && panesOf(tabs[index].root).find((one) => one.machine === machine && one.agent === agent);
    if (pane) return { index, pane };
  }
  return null;
}
