// The mouse and fingers: focus, menus, and borders that can be moved.
// `drag` is the border under the finger: `edge`, `divide` or the ID of a split.

let drag = null;

const inHerdr = (event) => layout.isOpen && state.phase === 'ready' && Boolean(state.status) && event.target.closest;

function pressed(event) {
  if (!inHerdr(event)) return;
  const { target } = event;
  if (ui.menu && !target.closest('#hd-context')) {
    ui.menu = null;
    draw();
  }
  if (event.button) return;
  const border = target.closest('[data-drag]');
  if (border) {
    event.preventDefault();
    drag = border.getAttribute('data-drag');
    border.setPointerCapture(event.pointerId);
    return;
  }
  focusPressed(event);
}

// The pane that is pressed, or has the keyboard, is the one with the focus.
function focusPressed(event) {
  const pane = inHerdr(event) && event.target.closest('[data-pane]');
  const id = pane && pane.getAttribute('data-pane');
  if (id && id !== tabNow().focus && paneAt(id)) focusPane(id, false);
}

function dragged(event) {
  if (!drag || !layout.isOpen) return;
  const side = document.querySelector('.hd-side').getBoundingClientRect();
  if (drag === 'edge') ui.width = Math.min(Math.max(Math.round((event.clientX * ui.width) / side.width), SIDEBAR.least), SIDEBAR.most);
  else if (drag === 'divide') ui.share = inBounds((event.clientY - side.top) / side.height);
  else dragBorder(event);
  shifted();
}

function dragBorder(event) {
  const found = placesOf(tabNow().root).borders.find(({ node }) => node.id === drag);
  if (!found) return;
  const { node, box } = found;
  const area = document.getElementById('hd-area').getBoundingClientRect();
  const ratio = node.split === 'right'
    ? ((event.clientX - area.left) / area.width - box.x) / box.w
    : ((event.clientY - area.top) / area.height - box.y) / box.h;
  tabNow().root = replaced(tabNow().root, node.id, { ...node, ratio: inBounds(ratio) });
}

function rightClicked(event) {
  if (!inHerdr(event) || state.overlay) return;
  const { target } = event;
  // Where the browser's own menu is of use, it stays.
  // What is in a view has the menus of the page.
  if (target.closest('input, textarea, #hd-context, .hd-view') || String(getSelection())) return;
  const [tab, room, pane] = ['tab', 'space', 'pane'].map((name) => target.closest(`[data-${name}]`));
  let menu = null;
  if (tab) menu = tabMenu(Number(tab.getAttribute('data-tab')));
  else if (room) menu = spaceMenu(allSpaces().find(({ id }) => id === room.getAttribute('data-space')));
  // There a long press selects text, and the button ⋮ is for the menu.
  else if (pane && event.pointerType !== 'touch') menu = paneMenu(paneAt(pane.getAttribute('data-pane')));
  if (!menu) return;
  event.preventDefault();
  openMenu(menu, { x: event.clientX, y: event.clientY });
}

function watchMouse() {
  document.addEventListener('pointerdown', pressed);
  document.addEventListener('pointermove', dragged);
  for (const end of ['pointerup', 'pointercancel']) document.addEventListener(end, () => { drag = null; });
  document.addEventListener('contextmenu', rightClicked);
  document.addEventListener('focusin', focusPressed);
  // The keys of a mode are not for the field that has the focus.
  document.addEventListener('keydown', (event) => {
    if (!layout.isOpen || !ui.mode || state.overlay) return;
    event.stopPropagation();
    onKey(event);
  }, true);
}
