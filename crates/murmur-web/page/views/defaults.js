// The password and the PIN that new rooms of this machine can begin with, as part
// of the settings. Nobody can read them, only use them.

const FIRST_KEYS = {
  password: ['Password', 'password', 'It lets a machine into the room as yours.'],
  pin: ['PIN', 'PIN', 'It proves that it is you who decides, and not an agent.'],
};

let defaultsFailure = null;

async function loadDefaults() {
  try {
    const { password, pin } = await call('asks/defaults', { ask: 'show' });
    state.defaults = { password, pin };
    defaultsFailure = null;
  } catch (failure) {
    defaultsFailure = failure;
  }
  draw();
}

function defaultsSettings() {
  const now = state.defaults;
  if (!now) return card({ key: 'defaults' }, defaultsFailure ? [failureLines(defaultsFailure), line(button('Try again', loadDefaults))] : faint('Asking'));
  const change = (kept, name) => button(name, () => withScript(lazy, ({ defaultEdit }) => openWithPin(defaultEdit(kept, name))), {
    id: `default-${kept}-${name}`, 'aria-label': `${name} the default ${FIRST_KEYS[kept][1]}`, blocked: whyNotManage(),
  });
  return card({ key: 'defaults' }, Object.entries(FIRST_KEYS).map(([kept, [name, , about]], index) => [
    index > 0 && divider(),
    h('div', { key: kept, class: 'line wraps' }, grow(word(name, 'medium'), now[kept] ? badge('LOCK', 'Set', 'good') : badge('LOCK_OPEN', 'Not set', 'plain')),
      (now[kept] ? ['Change', 'Remove'] : ['Set']).map((word) => change(kept, word))),
    note(about)]));
}

// The same in a few words, for the page of a room.
const defaultsWords = () => (state.defaults
  ? `Password: ${state.defaults.password ? 'set' : 'not set'} · PIN: ${state.defaults.pin ? 'set' : 'not set'}` : defaultsFailure ? 'Not known' : 'Asking');
