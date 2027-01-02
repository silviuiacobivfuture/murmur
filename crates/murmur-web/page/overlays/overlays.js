// Dialogs above the current view. Only one is open at a time.
//
// An open dialog is an object with its kind, what was typed in it, and for a
// question about the PIN the dialog that was open before.

const OVERLAY_WIDTHS = { help: 820, confirm: 420, address: 420, pin: 420, default: 420, rename: 420, limits: 420, net: 420, space: 420, name: 420, device: 420 };

function openOverlay(overlay) {
  state.overlay = overlay;
  state.menu = null;
  const wanted = OVERLAY_FOCUS[overlay.kind];
  focusNext = wanted ? wanted(overlay) : null;
  draw();
}

const OVERLAY_FOCUS = {
  help: () => 'shortcuts',
  finder: () => 'finder',
  rename: () => 'new-name',
  room: ({ what }) => ({ create: 'room-edit-name', join: 'room-edit-address', password: hasPassword() ? 'room-edit-current' : 'room-edit-password' }[what]),
  members: () => null,
  address: () => null,
  limits: () => 'limit-messages',
  space: () => 'limit-space',
  pin: (overlay) => (['set', 'forgot'].includes(overlay.purpose) ? 'pin-password' : 'pin-current'),
  net: (overlay) => (['add', 'rename'].includes(overlay.what) ? 'net-name' : 'net-password'),
  invite: ({ isHuman, made }) => (isHuman && !made ? 'human-name' : null),
  accept: () => 'invitation',
  problem: () => 'problem-copy',
  name: () => 'your-name',
  device: () => null,
  // The safe choice has the focus, so Enter loses nothing.
  confirm: () => 'confirm-cancel',
  ask: () => 'ask-later',
  permit: () => 'confirm-cancel',
};

function closeOverlay() {
  const { overlay } = state;
  // Changes that would be lost: it asks first.
  if (overlay && overlay.mayClose && !overlay.mayClose()) return;
  // Some open above another one, and go back there.
  state.overlay = (overlay && overlay.under) || null;
  if (overlay && overlay.kind === 'pin') cancelPin(overlay);
  draw();
}

function overlayView(overlay) {
  switch (overlay.kind) {
    case 'help': return lateView(seekScript, 'helpView');
    case 'finder': return finderView(overlay);
    case 'rename': return renameView(overlay);
    case 'address': return lateView(sheets, 'addressView', overlay);
    case 'pin': return pinView(overlay);
    case 'limits': return limitsView(overlay);
    case 'space': return spaceView(overlay);
    case 'net': return netView(overlay);
    case 'invite': return lateView(sheets, 'inviteView', overlay);
    case 'accept': return lateView(sheets, 'acceptView', overlay);
    case 'name': return nameView(overlay);
    case 'device': return deviceView(overlay);
    // Sheets and the layout herdr bring their own.
    default: return overlay.view ? overlay.view(overlay) : confirmView(overlay);
  }
}

let shownOverlay = null;
let focusBefore = null;
function drawOverlay() {
  const dialog = document.getElementById('overlay');
  const body = document.getElementById('overlay-body');
  let { overlay } = state;
  const view = overlay && overlayView(overlay);
  // What it was about is gone.
  if (overlay && !view) {
    state.overlay = null;
    overlay = null;
  }
  if (!overlay) {
    if (dialog.open) {
      dialog.close();
      body.replaceChildren();
      if (!focusNext && focusBefore && focusBefore.isConnected) focusBefore.focus({ preventScroll: true });
    }
    shownOverlay = null;
    return;
  }
  if (shownOverlay !== overlay) body.replaceChildren();
  shownOverlay = overlay;
  // The width is that of the contents, as in the window.
  dialog.className = overlay.kind === 'finder' ? 'finds' : overlay.look || (overlay.isSheet ? 'sheet' : '');
  dialog.style.width = `calc(min(${OVERLAY_WIDTHS[overlay.kind] || 540}px, 100vw - 64px) + 42px)`;
  show(body, view);
  if (!dialog.open) {
    focusBefore = document.activeElement;
    dialog.showModal();
  } else if (!focusNext && !dialog.contains(document.activeElement)) {
    // What had the focus is gone, and the keys must not go on behind the dialog.
    const first = body.querySelector('button, input, textarea');
    if (first) first.focus({ focusVisible: true });
  }
}

// The title of a dialog, with its close button.
const overlayTitle = (title) => h('header', { class: 'line' },
  grow(h('h2', { id: 'overlay-title', class: 'overlay-title' }, title)),
  iconButton('X', 'Close', closeOverlay, { tip: 'Close (Escape)' }));

// The buttons at the end of a dialog. The last one is the main one.
const overlayButtons = (...buttons) => h('div', { class: 'line ends' },
  button('Cancel', closeOverlay, { id: 'confirm-cancel' }), ...buttons);

// Returns whether the key was used.
function overlayKey(event) {
  const { overlay } = state;
  if (overlay.onkey && overlay.onkey(event)) return true;
  if (event.key === 'Escape' || (overlay.kind === 'help' && event.key === '?')) {
    closeOverlay();
    return true;
  }
  if (event.key === 'Enter' && overlay.submit && (pressedCommand(event) || isTyping())) {
    overlay.submit(pressedCommand(event));
    return true;
  }
  if (overlay.kind === 'finder' && isPlain(event) && /^Arrow(Up|Down)$/.test(event.key)) {
    stepFinder(overlay, event.key === 'ArrowDown' ? 1 : -1);
    return true;
  }
  if (overlay.kind === 'help' && isPlain(event) && /^[jk]$/.test(event.key)) {
    document.getElementById('shortcuts').scrollBy({ top: event.key === 'j' ? 60 : -60 });
    return true;
  }
  // The browser would otherwise search in a place of its own.
  return pressedCommand(event) && event.key.toLowerCase() === 'k';
}

const overlayDialog = document.getElementById('overlay');
overlayDialog.addEventListener('cancel', (event) => {
  event.preventDefault();
  if (state.overlay) closeOverlay();
});
// A click outside the content lands on the dialog itself.
overlayDialog.addEventListener('pointerdown', (event) => {
  if (event.target === overlayDialog) closeOverlay();
});
