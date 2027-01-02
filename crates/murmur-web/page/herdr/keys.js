// The keys of herdr: Ctrl+B first, then one of these. Each can be done with the
// mouse or a finger as well, by a button or a menu.

const WAYS = { h: 'left', j: 'down', k: 'up', l: 'right', arrowleft: 'left', arrowdown: 'down', arrowup: 'up', arrowright: 'right' };
const setMode = (mode) => {
  Object.assign(ui, { mode, aim: mode === 'navigate' ? spaceId() : null });
  draw();
};

// The group, the keys, what they do in words, and that.
const COMMANDS = [
  ['global', '?', 'keybinds', () => openKeys()],
  ['global', 's', 'settings', () => openOverlay({ kind: 'herdr-settings', view: herdrSettings })],
  ['global', 'q', 'exit: back to murmur', () => setLayout('murmur')],
  ['global', 'shift+r', 'reload', () => reloadAll()],
  ['global', 'o', 'open what waits for you', () => openWaiting()],
  ['global', 'b', 'toggle sidebar', () => toggleSidebar()],
  ['navigation', 'w', 'workspace navigation', () => setMode('navigate')],
  ['navigation', 'g', 'goto', () => openGoto()],
  ['views', 'a', 'find anything: each view, agent, room and action', () => openOverlay(finder('go'))],
  ['views', 'm', 'choose a view', () => openMenu(viewMenu(), middle())],
  ['views', 'i', 'the Inbox', () => openTab('Home')],
  ['workspaces / tabs', 'shift+n', 'new workspace', () => newSpace()],
  ['workspaces / tabs', 'shift+w', 'rename workspace', () => renameSpace()],
  ['workspaces / tabs', 'shift+d', 'close workspace', () => closeSpace()],
  ['workspaces / tabs', 'c', 'new tab', () => addTab()],
  ['workspaces / tabs', 'shift+t', 'rename tab', () => renameTab()],
  ['workspaces / tabs', 'p', 'previous tab', () => stepTab(-1)],
  ['workspaces / tabs', 'n', 'next tab', () => stepTab(1)],
  ['workspaces / tabs', '1..9', 'switch to tab', null],
  ['workspaces / tabs', 'shift+x', 'close tab', () => closeTab()],
  ['panes', 'v', 'split right', () => splitPane('right')],
  ['panes', '-', 'split down', () => splitPane('down')],
  ['panes', 'h/j/k/l', 'focus left, down, up, right', null],
  ['panes', 'shift+h/j/k/l', 'swap left, down, up, right', null],
  ['panes', 'tab', 'next pane', () => cyclePane(1)],
  ['panes', 'shift+tab', 'previous pane', () => cyclePane(-1)],
  ['panes', 'z', 'zoom', () => zoomPane()],
  ['panes', 'r', 'resize mode', () => setMode('resize')],
  ['panes', '[', 'copy mode: scroll with keys', () => setMode('copy')],
  ['panes', 'shift+p', 'rename pane', () => renamePane()],
  ['panes', 'x', 'close pane', () => closePane()],
  ['panes', 'e', 'open the page of the agent', () => openPageOf()],
];

const isPrefix = (event) => event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey && event.key.toLowerCase() === 'b';
const isModifier = ({ key }) => ['Shift', 'Control', 'Alt', 'Meta', 'CapsLock', 'AltGraph'].includes(key);
// Such as `shift+x`. A sign like ? is only itself.
const nameOfKey = ({ key, shiftKey, ctrlKey }) => {
  const isNamed = key.length > 1 || /[a-z]/i.test(key);
  return `${ctrlKey ? 'ctrl+' : ''}${shiftKey && isNamed ? 'shift+' : ''}${key.toLowerCase()}`;
};

// Returns whether the key was used.
function herdrKey(event) {
  if (isModifier(event)) return false;
  if (ui.menu) return menuKey(event);
  // While copying, Ctrl+B goes a page up.
  if (isPrefix(event) && ui.mode !== 'copy') {
    setMode(ui.mode === 'prefix' ? '' : 'prefix');
    return true;
  }
  if (!state.status) {
    ui.mode = '';
    return false;
  }
  if (ui.mode) return { prefix: prefixKey, navigate: navigateKey, resize: resizeKey, copy: copyKey }[ui.mode](event);
  if (pressedCommand(event) && event.key.toLowerCase() === 'k') openOverlay(finder('go'));
  else if (event.key === 'F1') openKeys();
  else if (chooseKey(event)) return true;
  // In a view all keys of the page count, and beside an agent only those with Alt: a
  // letter there must not answer what is asked.
  else if (ui.drawer && event.key === 'Escape') return escapeKey();
  else if (paneNow().place) return pageKey(event);
  else if (event.key === 'Escape') return escapeKey();
  else return pressedAlt(event) && pageKey(event);
  return true;
}

function escapeKey() {
  if (ui.drawer) {
    ui.drawer = false;
    draw();
  } else if (isTyping()) wantFocus(`feed-${paneNow().id}`);
  else return false;
  return true;
}

function prefixKey(event) {
  const name = nameOfKey(event);
  setMode('');
  if (/^[1-9]$/.test(name)) goTab(Number(name) - 1);
  else if (WAYS[name]) focusWay(WAYS[name]);
  else if (name.startsWith('shift+') && WAYS[name.slice(6)]) swapWay(WAYS[name.slice(6)]);
  else {
    const command = COMMANDS.find(([, keys, , run]) => run && keys === name);
    if (command) command[3]();
  }
  // Any other key only ends it, so that nothing is typed by mistake.
  return true;
}

function navigateKey(event) {
  const name = nameOfKey(event);
  const all = allSpaces();
  const place = all.findIndex(({ id }) => id === ui.aim);
  const by = { arrowup: -1, arrowdown: 1 }[name];
  if (by && all.length) ui.aim = all[(place + by + all.length) % all.length].id;
  else if (WAYS[name]) focusWay(WAYS[name]);
  else if (name === 'tab' || name === 'shift+tab') cyclePane(name === 'tab' ? 1 : -1);
  else if (/^[1-9]$/.test(name)) {
    if (all[name - 1]) {
      setMode('');
      goSpace(all[name - 1].id);
    }
  } else if (name === 'enter') {
    const { aim } = ui;
    setMode('');
    if (aim) goSpace(aim);
    giveKeys();
  } else if (name === '?') openKeys();
  else if (name === 'escape') {
    setMode('');
    giveKeys();
  }
  draw();
  return true;
}

function resizeKey(event) {
  const name = nameOfKey(event);
  if (WAYS[name]) changeRoot(resized(tabNow().root, tabNow().focus, WAYS[name]));
  else if (['escape', 'enter', 'r', 'q'].includes(name)) setMode('');
  return true;
}

function copyKey(event) {
  const name = nameOfKey(event);
  const pane = paneNow();
  const list = pane.place ? document.querySelector('.hd-view .scroll') : document.getElementById(`feed-${pane.id}`);
  // The browser copies what is selected.
  if (event.ctrlKey && name === 'ctrl+c') return false;
  if (!list || ['escape', 'q', 'enter'].includes(name)) {
    setMode('');
    return true;
  }
  const page = list.clientHeight;
  const by = {
    j: 40, arrowdown: 40, k: -40, arrowup: -40, 'ctrl+d': page / 2, 'ctrl+u': -page / 2, 'ctrl+f': page, 'ctrl+b': -page,
    pagedown: page, pageup: -page, g: -1e7, home: -1e7, 'shift+g': 1e7, end: 1e7,
  }[name];
  if (by) list.scrollTop += by;
  return true;
}

// Arrows move between the choices of an empty pane, and between the rows of the sidebar.
function chooseKey(event) {
  const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  const active = document.activeElement;
  const area = by && isPlain(event) && !isTyping() && active.closest && active.closest('.hd-choose, .hd-side');
  if (!area) return false;
  const rows = [...area.querySelectorAll('.hd-row')];
  const next = rows[Math.min(Math.max(rows.indexOf(active) + by, 0), rows.length - 1)];
  if (next) next.focus();
  return true;
}
