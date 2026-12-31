// Asks before something is lost.

const askFirst = (title, body, label, action) => ({ kind: 'confirm', title, body, label, action });

// The same with the murmur password, which is held only while this is open.
const askWithPassword = (...about) => ({ ...askFirst(...about), asksPassword: true, password: '', failure: null, waiting: false });

function confirmView(overlay) {
  const { action, asksPassword, password, failure } = overlay;
  let missing = null;
  if (overlay.waiting) missing = 'Checking the password';
  else if (asksPassword && !password) missing = 'Enter your murmur password first';
  const reason = blocked() || missing;
  const go = () => {
    if (!asksPassword) state.overlay = null;
    else {
      Object.assign(overlay, { password: '', failure: null, waiting: true });
      overlay.sent = { ...action, body: { ...action.body, password } };
    }
    act(overlay.sent || action);
  };
  if (asksPassword) overlay.submit = () => { if (!reason) go(); };
  return [
    overlayTitle(overlay.title),
    note(overlay.body),
    asksPassword && field('confirm-password', 'Murmur password', password, (value) => { overlay.password = value; }, { type: 'password' }),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    overlayButtons(button(overlay.label, go, { look: 'danger', blocked: reason })),
  ];
}
