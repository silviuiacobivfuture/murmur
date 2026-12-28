// Draws the layout herdr, and tells the page how to use it. All that it needs of
// the page is there before this is loaded.

function areaView() {
  const { root } = tabNow();
  const { panes, borders } = placesOf(root);
  const shown = visiblePanes();
  const isFramed = shown.length > 1;
  return h('div', { key: 'area', id: 'hd-area', class: 'hd-area' },
    // Always in the same order, so that a pane keeps its place in the page.
    [...shown].sort((a, b) => (a.id < b.id ? -1 : 1)).map((pane) => paneView(pane, isFramed ? panes.get(pane.id) : { x: 0, y: 0, w: 1, h: 1 }, isFramed)),
    isFramed && borders.map(({ node: { id, split, ratio }, box }) => h('div', {
      key: `border ${id}`, class: `hd-border ${split}`, 'data-drag': id, role: 'separator', 'aria-label': 'Border between panes',
      css: split === 'right' ? { left: percent(box.x + box.w * ratio), top: percent(box.y), height: percent(box.h) }
        : { top: percent(box.y + box.h * ratio), left: percent(box.x), width: percent(box.w) },
    })));
}

function herdrView() {
  if (!state.status || !state.status.session) {
    return h('div', { key: 'herdr', class: 'hd' }, state.status || state.connection === 'offline' ? null : sidebarView(),
      h('div', { key: 'main', class: 'hd-main' }, problems(), currentView(),
        h('div', { class: 'line hd-pad' }, button('Back to murmur', () => setLayout('murmur')))));
  }
  return h('div', { key: 'herdr', class: 'hd', css: { '--side': `${ui.width}ch` } },
    !isPhone() && sidebarView(),
    h('div', { key: 'main', class: 'hd-main' },
      isPhone() ? phoneBar() : tabBar(),
      h('div', { key: 'bars', class: 'hd-bars' }, problems(), standInLine(), takeoverBar(), strayBar()),
      areaView(), modeBar()),
    isPhone() && ui.drawer && h('div', { key: 'drawer', class: 'hd-drawer' }, sidebarView()),
    toastView(), contextMenu());
}

// What decides where the buttons of the cards are.
let lastPlaces = '';
function notePlaces() {
  if (!state.status) return;
  const cards = visiblePanes().map((pane) => [pane.id, askedIn(pane).map(keyOf)]);
  const places = JSON.stringify([here.id, tabNow().root, tabNow().zoom, isPhone(), cards, takeovers().length, strays().length]);
  if (places !== lastPlaces) {
    cardsMoved = Date.now();
    setTimeout(draw, SETTLE + 20);
  }
  lastPlaces = places;
}

function drawHerdr() {
  layout.ink = ink;
  state.view = 'Home';
  if (state.status) {
    showWanted();
    followAgents();
  }
  tendFeeds();
  notePlaces();
  const before = state.status ? noteFeeds() : [];
  show(document.getElementById('main'), herdrView());
  ui.isLight = false;
  if (!state.status) return;
  fitPrompts();
  keepFeeds(before);
  placeMenu();
  const tabs = document.getElementById('hd-tabs');
  const isOver = Boolean(tabs) && tabs.scrollWidth > tabs.clientWidth + 1;
  if (isOver !== ui.isOver) {
    ui.isOver = isOver;
    draw();
  }
  keepSpaces();
  noteSeen();
  lookAtOthers();
}

for (const [kind, width] of [['herdr-goto', 900], ['herdr-keys', 640], ['herdr-ask', 440], ['herdr-settings', 520], ['herdr-card', 640]]) {
  OVERLAY_WIDTHS[kind] = width;
  OVERLAY_FOCUS[kind] = (overlay) => overlay.focus || (kind === 'herdr-ask' ? 'confirm-cancel' : null);
}

recallSpaces();
watchMouse();
layoutReady({
  draw: drawHerdr,
  key: herdrKey,
  open: (who) => showAgent(here.id, who),
  canGoBack: () => ui.drawer || Boolean(ui.menu) || Boolean(ui.mode),
  goBack: () => {
    Object.assign(ui, { drawer: false, menu: null, mode: '' });
    draw();
  },
  // Nothing of the agents stays when the layout is left.
  leave: () => {
    forgetFeeds();
    Object.assign(ui, { mode: '', menu: null, drawer: false });
  },
  forget: () => {
    forgetFeeds();
    others.known.clear();
    storedText = '';
    ui.spaces.clear();
  },
});
