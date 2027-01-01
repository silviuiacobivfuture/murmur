// The PIN that new rooms of this machine can begin with, as part of the settings.
// Nobody can read it, only use it. The default password until 0.6 can only go.

const FIRST_KEYS = {
  password: ['Password', 'password', 'It counts for nothing now. Your murmur password took its place.'],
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
  if (!state.defaults && defaultsFailure) return block({ key: 'defaults' }, failureLines(defaultsFailure), line(button('Try again', loadDefaults)));
  const now = state.defaults || {};
  const change = (kept, name) => button(name, () => withScript(lazy, ({ defaultEdit }) => openWithPin(defaultEdit(kept, name))), {
    id: `default-${kept}-${name}`, 'aria-label': `${name} the default ${FIRST_KEYS[kept][1]}`, blocked: whyNotManage(),
  });
  const lines = Object.entries(FIRST_KEYS).filter(([kept]) => kept === 'pin' || now[kept]).map(([kept, [name, , about]], index) => [
    h('div', { key: kept, class: 'line wraps' }, grow(word(name, 'medium'), now[kept] ? badge('LOCK', 'Set', 'good') : badge('LOCK_OPEN', 'Not set', 'plain')),
      (!now[kept] ? ['Set'] : kept === 'pin' ? ['Change', 'Remove'] : ['Remove']).map((word) => change(kept, word))),
    note(about)]);
  return state.defaults ? block({ key: 'defaults' }, lines) : ghost('defaults', 'Asking', lines);
}
