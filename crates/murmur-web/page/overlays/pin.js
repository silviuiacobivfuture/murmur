// Asks for the PIN, and sets, changes or removes it. The PIN is held
// only while this is open.

// `room` is set if it is for one that is not shown.
const pinPrompt = (purpose, held = [], room = undefined) => ({
  kind: 'pin', purpose, held, room, under: null, then: null, current: '', fresh: '', repeated: '', password: '', failure: null, waiting: false,
});

// In place of what nobody sees without the PIN. It comes by itself after that.
const lockedPart = () => h('div', { key: 'locked', class: 'block' }, badge('LOCK', 'Locked', 'plain'), note('This needs the PIN of the room.'),
  line(button('Unlock', () => openOverlay(pinPrompt('unlock')), { id: 'unlock-part', icon: 'LOCK_OPEN', look: 'primary', blocked: blocked() })));
// Whether something failed only because the page was locked meanwhile.
function isPinMissing({ code }) {
  if (code !== LOCKED) return false;
  state.unlocked = false;
  return true;
}

// Opens a dialog for something that needs the PIN, after asking for it.
function openWithPin(dialog) {
  if (!isLocked()) openOverlay(dialog);
  else openOverlay({ ...pinPrompt('unlock'), then: dialog });
}

// Keeps an action until the PIN is given, and asks for it.
function holdForPin(action) {
  const asked = pinFor(action.room);
  if (asked && asked.purpose === 'unlock') {
    asked.held.push(action);
    draw();
    return;
  }
  const prompt = pinPrompt('unlock', [action], action.room);
  prompt.under = state.overlay;
  openOverlay(prompt);
}

// The open question for the PIN of a room. That of another one may be above it.
function pinFor(room = here.id) {
  let { overlay } = state;
  while (overlay && !(overlay.kind === 'pin' && (overlay.room || here.id) === room)) overlay = overlay.under;
  return overlay || null;
}

function refusePin(overlay, failure) {
  Object.assign(overlay, { failure, waiting: false, current: '', password: '' });
  wantFocus(['set', 'forgot'].includes(overlay.purpose) ? 'pin-password' : 'pin-current');
}

// Carries out what was waiting, once.
function acceptPin(room) {
  const overlay = pinFor(room);
  if (!overlay) return;
  let above = state.overlay;
  if (above === overlay) state.overlay = overlay.under;
  else {
    while (above.under !== overlay) above = above.under;
    above.under = overlay.under;
  }
  if (typeof overlay.then === 'function') overlay.then();
  else if (overlay.then) openOverlay(overlay.then);
  for (const action of overlay.held) act(action, true);
}

// Nothing that was waiting happens.
function cancelPin(overlay) {
  state.overlay = overlay.under;
  for (const action of overlay.held) {
    refused(action, {
      code: LOCKED,
      ...(overlay.purpose === 'set' ? {
        code: NEEDS_PIN, message: 'no PIN was set', why: 'more would pass without you, and any program here could then allow it', fix: 'try again and set a PIN',
      } : { message: 'the PIN was not entered', why: 'this room asks for a PIN before you can do this', fix: 'try again and enter the PIN' }),
    });
  }
}

const PIN_TEXTS = {
  unlock: ['Unlock', 'What needs the PIN then works until the page locks again.', 'Unlock'],
  held: ['Enter your PIN', 'This room asks for it before you can do this. What you asked for then happens.', 'Continue'],
  first: ['This needs a PIN first', 'More would pass without asking you. Without a PIN, any program that runs on your machines could allow that too. Set one, and what you asked for then happens. Your murmur password shows that it is you.', 'Set PIN and go on'],
  set: ['Set a PIN', 'It applies to the whole room. This page never stores it, so keep it somewhere safe. Your murmur password shows that you set it and not a program.', 'Set PIN'],
  change: ['Change the PIN', 'It applies to the whole room.', 'Change PIN'],
  forgot: ['Set a new PIN', 'Your murmur password replaces the PIN that you forgot. The new PIN applies to the whole room.', 'Set new PIN'],
  forgotHeld: ['Set a new PIN', 'Your murmur password replaces the PIN that you forgot. The new PIN applies to the whole room. What you asked for then happens.', 'Set new PIN and go on'],
  remove: ['Remove the PIN', 'Anything that can run commands on your machines can then act as you.', 'Remove PIN'],
};

function pinView(overlay) {
  const { purpose, failure } = overlay;
  const [name, about, label] = PIN_TEXTS[overlay.held.length ? { set: 'first', forgot: 'forgotHeld' }[purpose] || 'held' : purpose];
  // Each room has its own PIN, so it has to be clear which one is meant.
  const title = isAway(overlay) ? `${purpose === 'forgot' ? 'Set a new PIN for' : 'Enter the PIN of'} ${roomCalled(overlay.room)}` : name;
  const asksPassword = ['set', 'forgot'].includes(purpose);
  const asksCurrent = !asksPassword;
  const asksNew = asksPassword || purpose === 'change';
  const differ = asksNew && overlay.fresh !== overlay.repeated;
  let missing = null;
  if (overlay.waiting) missing = 'Checking the PIN';
  else if (asksPassword && !overlay.password) missing = 'Enter your murmur password first';
  else if ((asksCurrent && !overlay.current) || (asksNew && !overlay.fresh)) missing = 'Enter the PIN first';
  else if (differ) missing = 'The two new PINs differ';
  const reason = blocked() || missing;
  overlay.submit = () => { if (!reason) submitPin(overlay); };
  const secret = (id, hint, name) => field(id, hint, overlay[name], (value) => { overlay[name] = value; }, {
    type: 'password', autocomplete: 'off',
  });
  return [
    overlayTitle(title),
    note(about),
    asksCurrent && secret('pin-current', asksNew ? 'Current PIN' : 'PIN', 'current'),
    asksPassword && secret('pin-password', 'Murmur password', 'password'),
    asksNew && secret('pin-new', 'New PIN', 'fresh'),
    asksNew && secret('pin-repeated', 'New PIN again', 'repeated'),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    differ && overlay.repeated && h('p', { key: 'differ', class: 'small warn' }, 'The two new PINs differ'),
    asksCurrent && h('div', { key: 'forgot', class: 'line' }, button('Forgot the PIN?', () => forgetPin(overlay), { small: true, blocked: pinIsTheirs(overlay) ? 'Only the owner of a room knows its password, which this needs' : overlay.waiting && 'Checking the PIN' })),
    overlayButtons(button(label, overlay.submit, { look: 'primary', blocked: reason })),
  ];
}

const pinIsTheirs = ({ room }) => rooms().some(({ id, is_shown: isShown, is_own: isOwn }) => (room ? id === room : isShown) && !isOwn);

// What waits for the PIN goes on once a new one is set.
function forgetPin(overlay) {
  Object.assign(overlay, { purpose: 'forgot', current: '', failure: null });
  wantFocus('pin-password');
  draw();
}

function submitPin(overlay) {
  const { purpose, current, fresh, password } = overlay;
  Object.assign(overlay, { current: '', fresh: '', repeated: '', password: '', failure: null, waiting: true });
  act(purpose === 'unlock'
    ? { kind: 'unlock', path: 'unlock', body: { pin: current }, room: overlay.room }
    : {
      kind: 'pin', pin: purpose, path: 'pin', room: overlay.room,
      body: { current: ['set', 'forgot'].includes(purpose) ? null : current, new: purpose === 'remove' ? null : fresh, password: password || null, ...(purpose === 'forgot' && { forgot: true }) },
    });
}
