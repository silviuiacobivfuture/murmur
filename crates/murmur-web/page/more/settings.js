// What murmur does with a message without an address, as part of the settings.

// Whether the Human wants to see the address before every message. Belongs to the
// computer, so it is read from there.
const routing = { always: null, tune: {}, failure: null };

// What a screen says before it is turned on. Starting a Claude uses the plan of the Human.
const ROUTER_ABOUT = 'The router is a Claude in no room. It knows all your rooms, hands your words on to the right agent, and can ask you back. It starts when you write the first time, and it uses your Claude plan. It cannot approve or change anything.';

function turnRouter(on) {
  act({ kind: 'router', on, path: 'asks/route', body: { ask: 'turn', on }, after: loadRouterTalk });
}

function routerSwitch() {
  const { state: now, words } = routerNow();
  const isOn = now !== 'off';
  const isBusy = isPending(({ kind }) => kind === 'router');
  return [
    h('label', { key: 'router', class: 'line permission' }, h('input', { type: 'checkbox', id: 'router-on', checked: isOn, disabled: Boolean(blocked()) || isBusy, onchange: () => {
      turnRouter(!isOn);
      draw();
    } }), word('Let a router find who gets my messages', 'medium')),
    note(isOn && words ? words : ROUTER_ABOUT),
    isOn && line(button('Open its chat', () => openView('Router'), { icon: 'TREE_STRUCTURE' }), now === 'away' && button('Start it again', () => turnRouter(true), { icon: 'ARROWS_CLOCKWISE', blocked: blocked() || (isBusy && 'murmur does it now') })),
  ];
}

async function loadRouting() {
  try {
    const { always_ask: always, tune = {} } = await call('asks/route', { ask: 'show' }, 25000, '');
    Object.assign(routing, { always, tune });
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
  const lines = [...routerSwitch(), h('label', { class: 'line permission' }, h('input', { type: 'checkbox', id: 'always-ask', checked: always, disabled: Boolean(blocked()) || isPending(({ kind }) => kind === 'routing'), onchange: change }),
      word('Always show me who gets a message first', 'medium')),
    note('On: you see each address first, and the router gets none of these messages. Off: the router gets them if it runs. If none runs, murmur sends at once when it is sure, and asks when it is not.'),
    latePart(driveScript, 'routerTune', 'router', routing.tune, (body) => act({ kind: 'routing', path: 'asks/route', body, after: loadRouting }))];
  return always === null ? ghost('routing', 'Asking', lines) : block({ key: 'routing' }, lines);
}

Object.assign(CARD_TEXTS, {
  router: [({ on }) => (on ? 'The router was not turned on' : 'The router was not turned off'), ({ on }) => (on ? 'The router is on' : 'The router is off')],
  routing: [() => 'What murmur does with a message without an address is unchanged', ({ body }) => (body.ask === 'tune' ? 'The router uses another model or effort now' : body.always_ask ? 'murmur shows you who gets a message first' : 'murmur sends at once when it is sure')],
});
