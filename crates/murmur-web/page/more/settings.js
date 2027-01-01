// What murmur does with a message without an address, as part of the settings.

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

Object.assign(CARD_TEXTS, {
  routing: [() => 'What murmur does with a message without an address is unchanged', ({ body }) => (body.always_ask ? 'murmur shows you who gets a message first' : 'murmur sends at once when it is sure')],
});
