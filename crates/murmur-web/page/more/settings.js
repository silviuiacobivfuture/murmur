// Settings of the computer that are on no other screen.

// Whether the Human wants to see the address before every message. Belongs to the
// computer, so it is read from there.
const routing = { always: null, failure: null };

async function loadRouting() {
  try {
    routing.always = (await call('asks/route', { ask: 'show' }, 25000, '')).always_ask;
    routing.failure = null;
  } catch (failure) {
    routing.failure = failure;
  }
  draw();
}

function routeSettings() {
  const { always, failure } = routing;
  if (always === null && failure) return block({ key: 'routing' }, failureLines(failure), line(button('Try again', loadRouting)));
  const change = (event) => {
    act({
      kind: 'routing', path: 'asks/route', body: { ask: 'set', always_ask: event.target.checked },
      after: loadRouting,
    });
    // It shows what is set, and not what was asked for.
    draw();
  };
  const lines = [h('label', { class: 'line permission' }, h('input', { type: 'checkbox', id: 'always-ask', checked: always, disabled: Boolean(blocked()) || isPending(({ kind }) => kind === 'routing'), onchange: change }),
      word('Always show me who gets a message first', 'medium')),
    note('Off: murmur sends at once when it is sure, and asks when it is not.')];
  return always === null ? ghost('routing', 'Asking', lines) : block({ key: 'routing' }, lines);
}

function sendingSettings(current) {
  const options = [[false, 'PROHIBIT', 'Standard'], [true, 'ARROW_UP', 'Faster']];
  return block({ key: 'sending' },
    h('div', { class: 'line wraps' }, word('Faster sending on poor connections', 'medium'), segmented('Way of sending', options, current, (fast) => {
      if (fast !== current && isOnline()) act({ kind: 'sending', path: 'sending', body: { fast } });
    })),
    // As in murmur-proto.
    note(`Files leave ${thisMachine()} much faster over Wi-Fi or mobile networks that lose packets. It can slow down other traffic on the same connection, and the method is not proven yet. Connections open again when you change it.`));
}

// As in murmur-core.
const POPUPS = {
  simple: 'A notification closes by itself, and a click opens murmur. You see the reason there before you decide.',
  buttons: 'Notifications have Allow and Deny. Quicker, but easier to press by mistake, and with dunst they open a menu that takes the keyboard.',
  off: 'No notifications. Agents wait until you open murmur or look at its status bar.',
};

function popupSettings(current) {
  const options = [['simple', 'BELL_RINGING', 'Simple'], ['buttons', 'SHIELD_CHECK', 'With buttons'], ['off', 'PROHIBIT', 'Off']];
  return block({ key: 'popups' },
    h('div', { class: 'line wraps' }, word(`Show them on ${thisMachine()}`, 'medium'), segmented('Notifications', options, current, (popups) => {
      if (popups !== current && isOnline()) act({ kind: 'popups', path: 'popups', body: { popups } });
    })),
    note(POPUPS[current]));
}

Object.assign(CARD_TEXTS, {
  routing: [() => 'What murmur does with a message without an address is unchanged', ({ body }) => (body.always_ask ? 'murmur shows you who gets a message first' : 'murmur sends at once when it is sure')],
});
