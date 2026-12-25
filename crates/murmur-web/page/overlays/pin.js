// Asks for the control PIN, and sets, changes or removes it. The PIN is held
// only while this is open.

const pinPrompt = (purpose, held = []) => ({
  kind: 'pin', purpose, held, under: null, current: '', fresh: '', repeated: '', failure: null, waiting: false,
});

// Keeps an action until the PIN is given, and asks for it.
function holdForPin(action) {
  const { overlay } = state;
  if (overlay && overlay.kind === 'pin' && overlay.purpose === 'unlock') {
    overlay.held.push(action);
    draw();
    return;
  }
  const prompt = pinPrompt('unlock', [action]);
  prompt.under = overlay;
  openOverlay(prompt);
}

function refusePin(overlay, failure) {
  Object.assign(overlay, { failure, waiting: false, current: '' });
  wantFocus(overlay.purpose === 'set' ? 'pin-new' : 'pin-current');
}

// Carries out what was waiting, once.
function acceptPin() {
  const { overlay } = state;
  if (!overlay || overlay.kind !== 'pin') return;
  state.overlay = overlay.under;
  for (const action of overlay.held) act(action, true);
}

// Nothing that was waiting happens.
function cancelPin(overlay) {
  state.overlay = overlay.under;
  for (const action of overlay.held) {
    refused(action, {
      code: LOCKED,
      message: 'the control PIN was not entered',
      why: 'this session asks for a PIN before you can change who has access',
      fix: 'try again and enter the PIN',
    });
  }
}

const PIN_TEXTS = {
  unlock: ['Unlock', 'Changing who has access then works until the page locks again.', 'Unlock'],
  held: ['Enter your control PIN', 'This session asks for it before you can change who has access. What you asked for then happens.', 'Continue'],
  set: ['Set a control PIN', 'It applies to the whole session. This page never stores it, so keep it somewhere safe.', 'Set PIN'],
  change: ['Change the control PIN', 'It applies to the whole session.', 'Change PIN'],
  remove: ['Remove the control PIN', 'Anything that can run commands on your machines can then act as you.', 'Remove PIN'],
};

function pinView(overlay) {
  const { purpose, failure } = overlay;
  const [title, about, label] = PIN_TEXTS[overlay.held.length ? 'held' : purpose];
  const asksCurrent = purpose !== 'set';
  const asksNew = purpose === 'set' || purpose === 'change';
  const differ = asksNew && overlay.fresh !== overlay.repeated;
  let missing = null;
  if (overlay.waiting) missing = 'Checking the PIN';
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
    asksNew && secret('pin-new', 'New PIN', 'fresh'),
    asksNew && secret('pin-repeated', 'New PIN again', 'repeated'),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    differ && overlay.repeated && h('p', { key: 'differ', class: 'small warn' }, 'The two new PINs differ'),
    overlayButtons(button(label, overlay.submit, { look: 'primary', blocked: reason })),
  ];
}

function submitPin(overlay) {
  const { purpose, current, fresh } = overlay;
  Object.assign(overlay, { current: '', fresh: '', repeated: '', failure: null, waiting: true });
  act(purpose === 'unlock'
    ? { kind: 'unlock', path: 'unlock', body: { pin: current } }
    : {
      kind: 'pin', pin: purpose, path: 'pin',
      body: { current: purpose === 'set' ? null : current, new: purpose === 'remove' ? null : fresh },
    });
}
