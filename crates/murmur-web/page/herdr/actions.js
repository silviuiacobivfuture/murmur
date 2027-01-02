// What the Human can do with workspaces, tabs and panes. All of it only changes
// what is shown: agents and rooms go on, whatever is closed here.

// After panes moved, a card can be under the finger that pressed something else.
function shifted() {
  cardsMoved = Date.now();
  draw();
}

function focusPane(id, isAsked = true) {
  const tab = tabNow();
  if (tab.focus !== id) {
    tab.focus = id;
    // Zoomed, or on a phone, another pane takes the place.
    if (isSingle()) cardsMoved = Date.now();
  }
  if (isAsked) giveKeys();
  draw();
}

// Gives the keyboard to the pane: to its line to write in, or its choices.
function giveKeys() {
  const pane = paneNow();
  if (pane.place) wantFocus(isLive(pane) ? 'hd-view' : `view-${pane.id}`);
  else if (!pane.agent) wantFocus(`choose-${pane.id}-0`);
  else if (!isTouch.matches && !isSmall()) wantFocus(agentAt(whoIn(pane)) ? `prompt-${pane.id}` : `feed-${pane.id}`);
}

function changeRoot(root, focus = tabNow().focus) {
  Object.assign(tabNow(), { root, focus });
  shifted();
}

function splitPane(split, id = tabNow().focus) {
  const { root } = tabNow();
  if (panesOf(root).length >= MOST_PANES) {
    addDone(`A tab has room for ${MOST_PANES} panes. Open a new tab`);
    draw();
    return;
  }
  const fresh = newPane();
  tabNow().zoom = false;
  changeRoot(splitAt(root, id, split, fresh), fresh.id);
  giveKeys();
}

function focusWay(way) {
  const next = !isSingle() && neighbour(tabNow().root, tabNow().focus, way);
  if (next) focusPane(next);
}

function cyclePane(by) {
  const panes = panesNow();
  focusPane(panes[(panes.indexOf(paneNow()) + by + panes.length) % panes.length].id);
}

function swapPanes(a, b) {
  const { root } = tabNow();
  if (a && b && a !== b) changeRoot(swapped(root, paneAt(a), paneAt(b)));
}
const swapWay = (way) => swapPanes(tabNow().focus, neighbour(tabNow().root, tabNow().focus, way));

// What is shown comes by itself, so this only connects again.
function reloadAll() {
  if (!isOnline()) return retryNow();
  addNo('murmur is connected. Nothing has to be loaded again');
  return draw();
}

function zoomPane(id = tabNow().focus) {
  const tab = tabNow();
  if (panesOf(tab.root).length < 2) return;
  Object.assign(tab, { zoom: tab.focus === id ? !tab.zoom : true, focus: id });
  giveKeys();
  shifted();
}

const goesOn = (panes) => {
  const names = panes.filter((pane) => pane.agent && agentAt(whoIn(pane))).map((pane) => nameIn(whoIn(pane)));
  if (names.length) addDone(names.length === 1 ? `Closed only the view. ${names[0]} goes on` : `Closed only the view. ${names.length} agents go on`);
};

function closePane(id = tabNow().focus) {
  const tab = tabNow();
  const panes = panesOf(tab.root);
  if (panes.length === 1) {
    closeTab();
    return;
  }
  goesOn([paneIn(tab.root, id)]);
  const place = panes.findIndex((pane) => pane.id === id);
  const root = replaced(tab.root, id, null);
  tab.zoom = tab.zoom && isSplitNode(root);
  changeRoot(root, tab.focus === id ? panes[place ? place - 1 : 1].id : tab.focus);
  giveKeys();
}

function emptyPane(pane) {
  dropPlace(pane);
  Object.assign(pane, { machine: null, agent: null });
  focusPane(pane.id);
}

function fillPane(id, { machine, name }) {
  const pane = paneAt(id);
  if (!pane) return;
  dropPlace(pane);
  Object.assign(pane, { machine, agent: name });
  tabNow().focus = id;
  ui.drawer = false;
  giveKeys();
  shifted();
}

function goTab(index) {
  const own = space();
  if (!own.tabs[index]) return;
  own.tab = index;
  ui.drawer = false;
  giveKeys();
  shifted();
}
const stepTab = (by) => goTab((space().tab + by + space().tabs.length) % space().tabs.length);

function addTab(pane = newPane()) {
  const own = space();
  own.tabs.splice(own.tab + 1, 0, newTabOf(pane));
  goTab(own.tab + 1);
}

function closeTab(index = space().tab) {
  const own = space();
  goesOn(panesOf(own.tabs[index].root));
  own.tabs.splice(index, 1);
  // A workspace always has a tab, as its room goes on.
  if (!own.tabs.length) own.tabs.push(newTabOf());
  goTab(Math.min(own.tab > index ? own.tab - 1 : own.tab, own.tabs.length - 1));
}

function goSpace(id) {
  if (id !== spaceId()) {
    if (mustStay()) {
      addDone(mustStay());
      draw();
      return;
    }
    switchRoom(id);
  }
  ui.drawer = false;
  shifted();
}

// Shows an agent: where it already is, in the pane that is empty, or in a new tab.
function showAgent(room, who) {
  if (!state.status) {
    ui.want = { room, who };
    return;
  }
  if (room !== spaceId() && room !== here.id) {
    if (!mustStay()) ui.want = { room, who };
    goSpace(room);
    return;
  }
  const found = agentAt(who);
  if (!found) {
    addDone(`${who} is not enabled now`);
    draw();
    return;
  }
  const one = { machine: hex(found.machine.id), name: found.agent.name };
  const place = placeOfAgent(spaceId(), one.machine, one.name);
  ui.drawer = false;
  if (place) {
    if (place.index !== space().tab) goTab(place.index);
    // A zoomed tab goes on showing one pane, as in herdr.
    focusPane(place.pane.id);
  } else if (isEmptyPane(paneNow())) fillPane(paneNow().id, one);
  else addTab(newPane(one.machine, one.name));
}

function showWanted() {
  const { want } = ui;
  if (!want || !state.status || want.room !== here.id) return;
  ui.want = null;
  showAgent(want.room, want.who);
}

function toggleSidebar() {
  if (isSmall()) ui.drawer = !ui.drawer;
  else ui.hasSidebar = !ui.hasSidebar;
  shifted();
}

// The page's own view of the agent: what it exchanged with others, its subagents and how
// it is set. One that left has only its messages.
function openPageOf(pane = paneNow()) {
  const who = whoIn(pane);
  if (!who) return;
  if (agentAt(who)) openWork(who);
  else openConversation(who);
}

const newSpace = () => openOverlay({ kind: 'herdr-ask', view: newSpaceView });
const renameTab = (index = space().tab) => {
  const tab = space().tabs[index];
  askName('rename tab', tab.name, (name) => { tab.name = name; });
};
const renamePane = (pane = paneNow()) => askName('rename pane', pane.name, (name) => { pane.name = name; });
function renameSpace(room = allSpaces().find(({ id }) => id === spaceId())) {
  if (!room) return;
  askName('rename workspace', spaceName(room), (name) => {
    if (!ui.spaces.has(room.id)) ui.spaces.set(room.id, { label: '', tab: 0, tabs: [] });
    ui.spaces.get(room.id).label = name === room.name ? '' : name;
  }, `Only in this browser. The room itself is still called ${room.name}.`);
}

function closeSpace(room = allSpaces().find(({ id }) => id === spaceId())) {
  if (!room) return;
  const { tabs = [] } = ui.spaces.get(room.id) || {};
  const count = tabs.flatMap(({ root }) => panesOf(root)).length;
  openOverlay({
    kind: 'herdr-ask', view: sureView, focus: 'hd-sure', title: 'Close workspace?', detail: `${spaceName(room)} — ${plural(count, 'pane', 'panes')}`,
    note: 'This closes its tabs and panes here and starts with a new one. The room and its agents go on.',
    submit: () => {
      ui.spaces.delete(room.id);
      closeOverlay();
      shifted();
    },
  });
}
