// Asks for the PIN, and sets, changes or removes it. The PIN is held
// only while this is open.

// `session` is set if it is for one that is not shown.
const pinPrompt = (purpose, held = [], session = undefined) => ({
  kind: 'pin', purpose, held, session, under: null, then: null, current: '', fresh: '', repeated: '', password: '', failure: null, waiting: false,
});

// Opens a dialog for something that needs the PIN, after asking for it.
function openWithPin(dialog) {
  if (!isLocked()) openOverlay(dialog);
  else openOverlay({ ...pinPrompt('unlock'), then: dialog });
}

// Keeps an action until the PIN is given, and asks for it.
function holdForPin(action) {
  const asked = pinFor(action.session);
  if (asked && asked.purpose === 'unlock') {
    asked.held.push(action);
    draw();
    return;
  }
  const prompt = pinPrompt('unlock', [action], action.session);
  prompt.under = state.overlay;
  openOverlay(prompt);
}

// The open question for the PIN of a session. That of another one may be above it.
function pinFor(session = here.id) {
  let { overlay } = state;
  while (overlay && !(overlay.kind === 'pin' && (overlay.session || here.id) === session)) overlay = overlay.under;
  return overlay || null;
}

function refusePin(overlay, failure) {
  Object.assign(overlay, { failure, waiting: false, current: '', password: '' });
  wantFocus(overlay.purpose === 'set' ? 'pin-password' : 'pin-current');
}

// Carries out what was waiting, once.
function acceptPin(session) {
  const overlay = pinFor(session);
  if (!overlay) return;
  let above = state.overlay;
  if (above === overlay) state.overlay = overlay.under;
  else {
    while (above.under !== overlay) above = above.under;
    above.under = overlay.under;
  }
  if (overlay.then) openOverlay(overlay.then);
  for (const action of overlay.held) act(action, true);
}

// Nothing that was waiting happens.
function cancelPin(overlay) {
  state.overlay = overlay.under;
  for (const action of overlay.held) {
    refused(action, {
      code: LOCKED,
      message: 'the PIN was not entered',
      why: 'this session asks for a PIN before you can do this',
      fix: 'try again and enter the PIN',
    });
  }
}

const PIN_TEXTS = {
  unlock: ['Unlock', 'What needs the PIN then works until the page locks again.', 'Unlock'],
  held: ['Enter your PIN', 'This session asks for it before you can do this. What you asked for then happens.', 'Continue'],
  set: ['Set a PIN', 'It applies to the whole session. This page never stores it, so keep it somewhere safe. The session password shows that you set it and not a program.', 'Set PIN'],
  change: ['Change the PIN', 'It applies to the whole session.', 'Change PIN'],
  remove: ['Remove the PIN', 'Anything that can run commands on your machines can then act as you.', 'Remove PIN'],
};

function pinView(overlay) {
  const { purpose, failure } = overlay;
  const [name, about, label] = PIN_TEXTS[overlay.held.length ? 'held' : purpose];
  // Each session has its own PIN, so it has to be clear which one is meant.
  const title = isAway(overlay) ? `Enter the PIN of ${sessionCalled(overlay.session)}` : name;
  const asksCurrent = purpose !== 'set';
  const asksNew = purpose === 'set' || purpose === 'change';
  const differ = asksNew && overlay.fresh !== overlay.repeated;
  let missing = null;
  if (overlay.waiting) missing = 'Checking the PIN';
  else if (purpose === 'set' && !overlay.password) missing = 'Enter the session password first';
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
    purpose === 'set' && secret('pin-password', 'Session password', 'password'),
    asksNew && secret('pin-new', 'New PIN', 'fresh'),
    asksNew && secret('pin-repeated', 'New PIN again', 'repeated'),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    differ && overlay.repeated && h('p', { key: 'differ', class: 'small warn' }, 'The two new PINs differ'),
    overlayButtons(button(label, overlay.submit, { look: 'primary', blocked: reason })),
  ];
}

function submitPin(overlay) {
  const { purpose, current, fresh, password } = overlay;
  Object.assign(overlay, { current: '', fresh: '', repeated: '', password: '', failure: null, waiting: true });
  act(purpose === 'unlock'
    ? { kind: 'unlock', path: 'unlock', body: { pin: current }, session: overlay.session }
    : {
      kind: 'pin', pin: purpose, path: 'pin',
      body: { current: purpose === 'set' ? null : current, new: purpose === 'remove' ? null : fresh, password: purpose === 'set' ? password : null },
    });
}
