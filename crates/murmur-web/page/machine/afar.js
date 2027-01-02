// What can be set on a machine from here, also if it is another one than the server of
// this page: what it lets the others do, how it tells the Human, what it keeps, its keys,
// rooms and network, and how it is repaired. The machine checks the PIN itself.

const settingLine = (name, about, control) => h('div', { key: name, class: 'line wraps setting' }, h('div', { class: 'lines grow' }, h('span', { class: 'medium' }, name), h('span', { class: 'small soft' }, about)), control);

async function readSettings(id) {
  const known = gaugesOf(id);
  if (known.isLooking) return;
  Object.assign(known, { isLooking: true, setFailure: null });
  try {
    ({ settings: known.settings } = settingsIn(await askControl({ ask: 'look', machine: machineById(id).name })));
  } catch (failure) {
    if (failure.code === LOCKED) state.unlocked = false;
    known.setFailure = failure;
  }
  known.isLooking = false;
  draw();
}
const settingsIn = ({ result, ...settings }) => ({ settings: result === 'settings' ? settings : null });

// What is allowed there is different now.
function permitsChanged(id) {
  readSettings(id);
  lookSsh(id);
}

const maySet = (machine) => machine.is_this || (gaugesOf(hex(machine.id)).settings || {}).control === 'yes';
const localAsk = (ask, more = {}) => ({ request: 'local', ask, ...more });

// Has the machine carry out `change`. Where nobody allowed it yet, that comes first.
// `more` can hold a room, a password, `sure`, and the sheet that asked.
function setThere(machine, change, done, more = {}) {
  if (!maySet(machine) && !(change.request === 'local' && change.ask === 'check')) {
    permitSheet(machine.name, ['control'], more.sheet ? null : () => readSettings(hex(machine.id)));
    return;
  }
  const { room = null, password = null, sure = false, sheet } = more;
  actThere(machine, { ask: 'do', machine: machine.name, ...(room && { room }), change, sure, ...(password && { password }) }, done, sheet, change);
}

// What was typed in secret is never kept to be sent again, not even until the PIN is given.
const holdsSecret = (password, { code, pin, new: typed, password: inside } = {}) => Boolean(password || code || pin || typed || inside);

async function actThere(machine, body, done, sheet, change) {
  const id = hex(machine.id);
  const known = gaugesOf(id);
  const action = { kind: sheet ? 'afar-typed' : 'afar', machine: machine.name, done, path: 'asks/control', body, patience: 80000, sheet, isSecret: holdsSecret(body.password, change), after: (reply) => answeredThere(machine, reply, body, done, change) };
  if (sheet) Object.assign(sheet, { sent: action, waiting: true, failure: null });
  known.said = '';
  await act(action);
}

function answeredThere(machine, reply, body, done, change) {
  const id = hex(machine.id);
  const known = gaugesOf(id);
  const { result } = reply || {};
  if (result === 'warns') {
    const { title, yes } = WARNED[change.request === 'local' ? change.ask : change.request] || { title: 'Change this', yes: 'Go on' };
    openOverlay(askChange({
      title: `${title} on ${machine.name}?`, on: machine.name, yes, isDanger: true, effects: { title: 'This happens:', lines: reply.lines },
      run: () => actThere(machine, { ...body, sure: true }, done, null, change),
    }));
    return;
  }
  const answer = result === 'done' ? reply.answer : null;
  if (answer && answer.reply === 'local') Object.assign(known, { said: answer.text || '', checks: (answer.checks || []).length ? answer.checks : known.checks });
  if (answer && answer.begun) return;
  if (body.ask === 'permit') permitsChanged(id);
  else readSettings(id);
}
const WARNED = {
  leave: { title: 'Leave the room', yes: 'Leave' }, set_web: { title: 'Turn the web page off', yes: 'Turn off' }, restart: { title: 'Restart murmur', yes: 'Restart' },
  at_login: { title: 'Do not start murmur at login', yes: 'Turn off' }, repair: { title: 'Repair murmur', yes: 'Repair' }, rollback: { title: 'Go back to the version before', yes: 'Go back' },
};
const afarDone = ({ machine, done }, reply) => {
  const { result, text } = reply || {};
  if (result === 'trying') return text;
  return result === 'waits' ? `${machine} is away. It gets this when it is back` : `${done} on ${machine}`;
};
const AFAR_TEXTS = [({ machine }) => `Nothing was changed on ${machine}`, afarDone];
Object.assign(CARD_TEXTS, { afar: AFAR_TEXTS, 'afar-typed': AFAR_TEXTS });

const ON_OFF = [[true, null, 'On'], [false, null, 'Off']];
const startWindowsLine = (machine, now, set, choose) => choose('windows', START_WINDOWS, aboutWindows(now, machine.name), [[null, null, now.all ? 'As all: on' : 'As all: off'], [true, null, 'On'], [false, null, 'Off']], now.own ?? null,
  (shown) => set({ request: 'defaults', ask: 'windows', shown }, 'Setting changed'));
const SHOWN_PIN = { password: 'password', pin: 'PIN' };
const PERMIT_STATES = { yes: ['Forbid', 'Allowed'], paused: ['Allow again', 'Paused, because the PIN of the room changed'], no: ['Allow', 'Not allowed'] };

const forbidPart = (machine, part) => askChange({
  title: `Forbid this on ${machine.name}?`, yes: 'Forbid', isDanger: true,
  effects: { title: 'Good to know:', lines: [`“${permitLabel(part)}” on ${machine.name} then needs somebody at ${machine.name}, or a new yes.`, 'What is open now ends, except SSH connections. Those go on until you close them.'] },
  run: () => actThere(machine, { ask: 'permit', machine: machine.name, allowed: false, parts: [part] }, 'Not allowed any more', null, {}),
});

function permitLines(machine, settings) {
  const closed = PERMIT_PARTS.map(([part]) => part).filter((part) => settings[part] !== 'yes');
  const then = () => permitsChanged(hex(machine.id));
  return [h('h3', { key: 'open', class: 'medium' }, 'What your other machines may do here'),
    closed.length > 0 && line(button('Allow it with one yes', () => permitSheet(machine.name, closed, then), { id: 'permit-all', icon: 'LOCK_OPEN', look: 'primary', blocked: blocked() })),
    PERMIT_PARTS.map(([part, name]) => {
      const [label, about] = PERMIT_STATES[settings[part]];
      return settingLine(name, about, button(label, settings[part] === 'yes' ? () => openOverlay(forbidPart(machine, part)) : () => permitSheet(machine.name, [part], then), { id: `part-${part}`, 'aria-label': `${label}: ${name}`, blocked: blocked() }));
    }),
    settings.starts === 'yes' && settingLine('Folders for new agents', 'See and remove those that you allowed.', button('Show', () => withScript(agentScript, (made) => made.openFolders(machine.name)), { id: 'start-folders', 'aria-label': 'Show: Folders for new agents', blocked: blocked() }))];
}

function afarPart(machine) {
  const id = hex(machine.id);
  const known = gaugesOf(id);
  if (known.setFailure) return h('div', { key: 'unset', class: 'lines', role: 'alert' }, failureLines(known.setFailure), line(button('Try again', () => readSettings(id), { id: 'set-again', blocked: blocked() })));
  const { settings: now } = known;
  if (!now) {
    if (!known.isLooking) readSettings(id);
    return note('Asking the machine');
  }
  const set = (change, done) => setThere(machine, change, done);
  const edit = (what, more) => (maySet(machine) ? openOverlay(afarEdit(machine, what, more)) : permitSheet(machine.name, ['control'], () => readSettings(id)));
  const [choose, press] = [chooseWith, pressWith];
  const { limits, files, received } = now.storage;
  const of = (limit, what) => (limit === null || limit === undefined ? `all ${what}` : `the newest ${limit} ${what}`);
  return h('div', { key: 'afar', class: 'block afar' },
    permitLines(machine, now),
    !maySet(machine) && note('You see its settings. To change one, allow your other machines first.'),
    choose('popups', 'Notifications', POPUP_WORDS[now.popups], [['simple', null, 'Simple'], ['buttons', null, 'With buttons'], ['off', null, 'Off']], now.popups, (popups) => set({ request: 'set_popups', popups }, 'Notifications changed')),
    choose('look', 'Look for new versions', 'It asks GitHub once a day which version is the newest.', ON_OFF, now.update_check, (enabled) => set({ request: 'updates', ask: 'look', enabled }, 'Setting changed')),
    startWindowsLine(machine, now.start_windows || USUAL_WINDOWS, set, choose),
    choose('ask', 'Always show me who gets it', 'For a message without an address. Off: only if murmur is not sure.', ON_OFF, now.always_ask, (always_ask) => set({ request: 'route', ask: 'set', always_ask }, 'Setting changed')),
    latePart(driveScript, 'routerTune', `router-${machine.name}`, now.router, (body) => set({ request: 'route', ...body }, 'The router there uses another model or effort')),
    choose('fast', 'Faster sending', 'Better on poor connections, and not proven yet.', ON_OFF, now.fast_sending, (enabled) => set({ request: 'set_fast_sending', enabled }, 'Setting changed')),
    choose('web', 'Web page', now.page ? 'Served there' : 'Not served', ON_OFF, Boolean(now.page), (enabled) => set({ request: 'set_web', enabled }, 'Web page changed')),
    settingLine('History', `Keeps ${of(limits.messages, 'messages')} for each agent, and ${of(limits.clips, 'clips')}`, press('limits', 'History', 'Change', () => edit('history', { old: limits }))),
    settingLine('Files of other machines', `${size(received)} of ${size(files.space)} used for files`, press('files', 'Files of other machines', 'Change', () => edit('files', { old: files }))),
    // The default password is from before 0.7. It counts for nothing now, and can only go.
    [now.default_password && ['password', true], ['pin', now.default_pin]].filter(Boolean).map(([kept, isSet]) => {
      const name = `Default ${SHOWN_PIN[kept]} for new rooms`;
      return settingLine(name, isSet ? 'Set' : 'Not set', h('div', { class: 'line' }, isSet && press(`remove-${kept}`, name, 'Remove', () => edit('remove', { kept })), kept === 'pin' && press(kept, name, isSet ? 'Change' : 'Set', () => edit('default', { kept, isSet }))));
    }),
    now.local && desktopLines(now.local, set, edit, press, choose),
    now.local_problem && failureLines(now.local_problem),
    roomLines(machine, now, edit),
    tasksLines(machine, press),
    netLines(now, edit, press),
    h('h3', { key: 'repair', class: 'medium' }, 'Check and repair'),
    h('div', { key: 'repairs', class: 'line wraps' }, [['Look for problems', 'check', 'Checked'], ['Repair', 'repair', 'Repaired what needs no answer'], ['Restart murmur', 'restart', 'murmur starts again'], ['Version before', 'rollback', 'Going back']]
      .map(([label, ask, done]) => button(label, () => set(localAsk(ask), done), { id: `do-${ask}`, blocked: blocked() || (isPending(({ kind }) => kind.startsWith('afar')) && 'Wait a moment') }))),
    known.said && h('p', { key: 'said', class: 'text soft', role: 'status' }, known.said),
    (known.checks || []).map((one) => h('div', { key: `check ${one.name}`, class: 'lines' },
      badge(...({ ok: ['CHECK_CIRCLE', one.name, 'good'], warning: ['WARNING', one.name, 'warn'] }[one.level] || ['WARNING_CIRCLE', one.name, 'bad'])),
      note([one.found, one.lost, one.fix && `Fix: ${one.fix}`].filter(Boolean).join('. ')))));
}
// As in murmur-core.
const POPUP_WORDS = {
  simple: 'A notification closes by itself, and a click opens murmur. You see the reason there before you decide.',
  buttons: 'Notifications have Allow and Deny. Quicker, but easier to press by mistake, and with dunst they open a menu that takes the keyboard.',
  off: 'No notifications. Agents wait until you open murmur or look at its status bar.',
};

// Whether murmur is there after the machine was off. What does that on a system can be
// missing, and then the reason is shown. An older murmur does not say it.
function atLoginLines(now, set, choose) {
  if (!now) return null;
  const name = 'Start murmur at login';
  if (now.problem) return [settingLine(name, 'This machine cannot do it'), failureLines(now.problem)];
  return choose('at-login', name, 'If this is off, the machine is away after a restart until you start murmur there.', ON_OFF, now.enabled, (enabled) => set(localAsk('at_login', { enabled }), enabled ? 'murmur now starts at login' : 'murmur does not start at login any more'));
}

function desktopLines(local, set, edit, press, choose) {
  return [
    atLoginLines(local.at_login, set, choose),
    settingLine('Program for new agents', local.terminal || 'murmur finds one', press('terminal', 'Program for new agents', 'Change', () => edit('terminal'))),
    hotkeyLines(local, set, press, edit),
    screenLines(local, set, choose),
  ];
}

// Which keys there are, whether they work, and what can be done about them.
function hotkeyLines({ keys, screen }, set, press, edit) {
  const about = keys && (!keys.installed ? 'Not set up' : keys.loaded === false ? 'Set up, but the desktop does not use them' : keys.keys.map((one) => `${one.action} ${one.keys}`).join(', '));
  return [
    settingLine('Hotkeys', keys ? about : 'There is no desktop on this machine', keys && h('div', { class: 'line' },
      keys.installed && press('keys-remove', 'Hotkeys', 'Remove', () => set(localAsk('remove_keys'), 'Hotkeys removed')),
      keys.installed && button('Test', () => set(localAsk('test_keys', { seconds: 20 }), 'Hotkeys tested'), { id: 'set-keys-test', tip: 'Somebody presses them there in the next 20 seconds', blocked: blocked() }),
      press('keys-change', 'Hotkeys', 'Change', () => edit('keys', { old: keys.installed ? keys.keys : [] })),
      press('keys', 'Hotkeys', keys.installed ? 'Repair' : 'Set up', () => set(localAsk('install_keys'), 'Hotkeys set up')))),
    keys && screen && pasteLine(screen, set),
    keys && keys.second && note('Both sets of keys work. The second set is for a Moonlight stream.'),
    keys && keys.problem && failureLines(keys.problem),
  ];
}

function roomLines(machine, now, edit) {
  const others = rooms().filter((room) => room.is_own && !now.rooms.some(({ id }) => id === room.id));
  return [h('h3', { key: 'rooms', class: 'medium' }, 'Rooms'),
    now.rooms.map((room) => settingLine(room.name, `${plural(room.machines, 'machine', 'machines')}${room.is_shared ? '. This room' : ''}`, actionMenu(`there-${room.id}`, `More for the room ${room.name}`, [
      { name: 'Rename', about: 'On all of its machines.', icon: 'PENCIL_SIMPLE', blocked: blocked(), run: () => edit('rename', { room }) },
      { name: 'Leave', about: 'You see first what is lost.', icon: 'X', blocked: blocked(), run: () => setThere(machine, { request: 'leave' }, 'Left the room', { room: room.id }) },
      // An invitation is made by a machine in the room, and this one is in the shared one.
      room.is_shared && { name: 'Invite somebody', about: 'With their own machines and agents.', icon: 'USER_PLUS', blocked: blocked() || guest(), run: inviteHere },
    ].filter(Boolean)))),
    h('div', { key: 'new room', class: 'line wraps' }, button('New room', () => edit('create', { hasDefault: now.default_password }), { id: 'there-new', icon: 'PLUS', blocked: blocked() }),
      others.length > 0 && menuButton('there-bring', 'Add this machine to another room', 'Add to a room', others.map(({ id, name }) => [id, name, '', 'STACK']), null, (id) => edit('bring', { room: others.find((room) => room.id === id) }), blocked()),
      button('Accept an invitation', () => acceptThere(machine), { id: 'there-accept', icon: 'SIGN_IN', blocked: blocked() }))];
}

const inviteHere = () => withScript(sheets, ({ inviteHuman }) => openWithPin(inviteHuman((state.status.humans.find((human) => human.is_you) || {}).name)));

// What a machine does only once its Human allowed that.
const onceAllowed = (machine, then) => (maySet(machine) ? then() : permitSheet(machine.name, ['control'], () => readSettings(hex(machine.id))));
const acceptThere = (machine) => onceAllowed(machine, () => withScript(sheets, ({ acceptEdit, acceptOn }) => openWithPin(machine.is_this ? acceptEdit()
  : acceptOn(machine.name, (change, sheet) => setThere(machine, change, 'Joined the room', { sheet })))));

// The key of Plane, once the room has tasks or a Plane. It gets to each machine by itself.
function tasksLines(machine) {
  const { plane: now, settings } = state.status;
  if ((!now && !(settings && settings.tasks)) || guest()) return null;
  const hasKey = Boolean(now) && (now.keepers || []).includes(machine.name);
  return [h('h3', { key: 'tasks', class: 'medium' }, 'Tasks'),
    settingLine('Key of Plane', hasKey ? 'It is on this machine' : 'Not yet. It comes by itself from your other machines', button('Open Plane', () => openView('Plane'), { key: 'plane-key' }))];
}

function netLines({ nets }, edit, press) {
  if (!nets) return null;
  return [h('h3', { key: 'nets', class: 'medium' }, 'Network'),
    nets.trusted.length === 0 && note('No net is trusted yet, so this machine stays where it is.'),
    nets.trusted.map((net) => {
      const isActive = JSON.stringify(nets.active) === JSON.stringify(net.id);
      const isFound = nets.found.some((one) => one.trusted === net.name);
      return settingLine(net.name, isActive ? 'In use' : isFound ? 'It can move there' : 'It is not logged in there', !isActive && isFound && press(`net-${net.name}`, net.name, 'Move', () => edit('net', { net: net.name })));
    })];
}

const WAITS_FOR = { set_popups: 'Notifications', set_limits: 'What it keeps', set_file_limits: 'Space for files', set_fast_sending: 'Faster sending', updates: 'Look for new versions', defaults: START_WINDOWS, route: 'Messages without an address', arrange: 'An agent moves to another room' };
const WAITS_LOCAL = { screen: 'Boxes and card on its screen', terminal: 'Program for new agents' };
const waitsFor = ({ request, ask }) => (request === 'local' ? WAITS_LOCAL[ask] || 'Badge beside the pointer' : WAITS_FOR[request] || 'A change');
// What the machine gets once it is back.
function waitingLines(machine) {
  const all = (state.status.waiting || []).filter((one) => one.machine === machine.name);
  if (!all.length) return null;
  return h('div', { key: 'waits', class: 'lines' }, h('h3', { class: 'medium' }, 'Waits until it is back'), all.map((one) => [
    settingLine(waitsFor(one.change), `Since ${when(one.since)}${one.needs_pin ? '. Change it once more: murmur does not have the PIN any more' : ''}`,
      button('Take back', () => actThere(machine, { ask: 'take_back', id: one.id }, 'Taken back', null, {}), { id: `back-${one.id}`, blocked: blocked() })),
    one.problem && failureLines(one.problem)]));
}
