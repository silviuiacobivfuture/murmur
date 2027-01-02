// The menus of a right-click. The buttons ⋮ and "menu" open the same ones.
// The open one is { x, y, label, items, from }, where an item is a name and what it does.

const spaceMenu = (room) => ({ label: spaceName(room), items: [
  ['Rename', () => renameSpace(room)], ['Close', () => closeSpace(room)]] });

const tabMenu = (index) => ({ label: `Tab ${tabLabel(space().tabs[index], index)}`, items: [
  ['New tab', () => addTab()], ['Rename', () => renameTab(index)], ['Close', () => closeTab(index)]] });

function paneMenu(pane) {
  const tab = tabNow();
  const isLast = panesOf(tab.root).length < 2;
  return { label: paneTitle(pane), items: [
    ['Rename pane', () => renamePane(pane)],
    pane.name && ['Clear pane name', () => {
      pane.name = '';
      draw();
    }],
    !isEmptyPane(pane) && ['Show something else', () => emptyPane(pane)],
    pane.id !== tab.focus && ['Swap with focused pane', () => swapPanes(pane.id, tab.focus)],
    ['Split right', () => splitPane('right', pane.id)],
    ['Split down', () => splitPane('down', pane.id)],
    !isLast && [tab.zoom ? 'Unzoom' : 'Zoom', () => zoomPane(pane.id)],
    !isLast && !isSmall() && ['Resize', () => {
      focusPane(pane.id, false);
      setMode('resize');
    }],
    pane.agent && ['Open its page', () => openPageOf(pane)],
    pane.agent && agentAt(whoIn(pane)) && ['More for this agent', () => openTalkMenu(whoIn(pane), { from: document.activeElement, at: middle() })],
    ['Close pane', () => closePane(pane.id)],
  ].filter(Boolean) };
}

const globalMenu = () => ({ label: 'murmur', items: [
  ['goto', openGoto],
  ['find anything, or do it', () => openOverlay(finder('go'))],
  ['views', () => openMenu(viewMenu(), middle())],
  ['settings', () => openOverlay({ kind: 'herdr-settings', view: herdrSettings })],
  ['keybinds', openKeys],
  blocking().length > 0 && [`${blocking().length} waiting for you`, openWaiting],
  !isSmall() && ['hide sidebar', toggleSidebar],
  state.status && state.status.pin_set && [isLocked() ? 'unlock' : 'lock', toggleLock],
  ['reload', reloadAll],
  ['exit: back to murmur', () => setLayout('murmur')],
].filter(Boolean) });

// For a menu that a key opened.
const middle = () => {
  const [x, y] = [innerWidth / 3, innerHeight / 4];
  return { x, y, left: x, right: x, top: y, bottom: y };
};

// `place` is the button that opened it, or where the mouse is.
function openMenu(menu, place) {
  const box = place.getBoundingClientRect ? place.getBoundingClientRect() : { left: place.x, bottom: place.y };
  ui.menu = { ...menu, x: box.left, y: box.bottom, from: document.activeElement };
  wantFocus('hd-item-0');
}

function shutMenu() {
  const { menu } = ui;
  ui.menu = null;
  if (menu && menu.from && menu.from.isConnected) menu.from.focus({ preventScroll: true });
  draw();
}

function contextMenu() {
  const { menu } = ui;
  return menu && h('div', { key: 'menu', id: 'hd-context', class: 'hd-menu', role: 'menu', 'aria-label': menu.label, css: { left: `${menu.x}px`, top: `${menu.y}px` } },
    menu.items.map(([name, run], index) => h('button', {
      key: name, type: 'button', id: `hd-item-${index}`, role: 'menuitem', onclick: () => {
        shutMenu();
        run();
      },
    }, name)));
}

// Keeps it inside of the window.
function placeMenu() {
  const box = ui.menu && document.getElementById('hd-context');
  if (!box) return;
  const { width, height } = box.getBoundingClientRect();
  const x = Math.max(0, Math.min(ui.menu.x, innerWidth - width - 4));
  const y = Math.max(0, Math.min(ui.menu.y, innerHeight - height - 4));
  if (x === ui.menu.x && y === ui.menu.y) return;
  Object.assign(ui.menu, { x, y });
  Object.assign(box.style, { left: `${x}px`, top: `${y}px` });
}

function menuKey(event) {
  const by = { ArrowDown: 1, ArrowUp: -1, j: 1, k: -1 }[event.key];
  if (event.key === 'Escape' || event.key === 'Tab') shutMenu();
  else if (by) {
    const items = [...document.querySelectorAll('#hd-context button')];
    items[(items.indexOf(document.activeElement) + by + items.length) % items.length].focus();
  } else return false;
  return true;
}
