// All rooms of the machine that serves this page, and one page for each: its
// name, who is in it, password and PIN, networks, lead, storage, and leaving it.
// Only the room that is shown is known in full, so opening one shows it.

// The daemon asks for as many.
const SHORTEST = 10;

function roomsView() {
  if (state.opened) return roomPage();
  const reason = whyNotManage();
  return [
    header('Rooms', isPhone() ? '' : 'A room connects your machines and their agents',
      button('Join a room', () => openWithPin(roomEdit('join')), { icon: 'SIGN_IN', blocked: reason, bareIcon: isPhone() }),
      button('New room', () => openWithPin(roomEdit('create')), { icon: 'PLUS', look: 'primary', blocked: reason, bareIcon: isPhone() })),
    column('rooms', WIDEST, rooms().map(roomCard),
      !rooms().length && roomCard({ id: here.id, name: state.status.room, is_own: true, is_shown: true, machines: machines().length, online: machines().filter(({ online }) => online).length, agents: allAgents(), waiting: 0, pin_set: state.status.pin_set }),
      reason && note(`${reason}: making, joining or leaving a room, its name and its password.`),
      note('Most people need one room. Make another one to keep work apart, or to work with a colleague.')),
  ];
}

function roomCard(room) {
  const mark = markOf(room);
  const about = [onlineOf(room), room.agents.length ? `Agents here: ${oneLine(room.agents.join(', '), 120)}` : 'No agents of this machine'].join(' · ');
  const reason = whyNotGo(room.id);
  return row({
    key: room.id, height: null, class: 'row card room-card', 'data-item': '', name: [`Open ${room.name}`, mark || 'yours', about].join(', '),
    'aria-disabled': reason ? 'true' : null, tip: reason, 'data-why': reason ? '' : null,
  }, reason ? null : () => openRoom(room.id), icon('STACK', 20, mark ? 'guest' : 'plain'),
  h('span', { class: 'lines grow' }, h('span', { class: 'line' }, word(room.name, 'heading'), mark ? word(mark, 'small guest') : faint('yours')),
    h('span', { class: 'small soft' }, about)),
  room.waiting > 0 && badge('BELL_RINGING', `${room.waiting} waiting`, 'warn'),
  h('span', { class: 'roomy line' }, room.pin_set !== undefined && badge(room.pin_set ? 'LOCK' : 'LOCK_OPEN', room.pin_set ? 'PIN' : 'No PIN', 'plain'),
    room.is_shown && rooms().length > 1 && badge('CHECK', 'Shown', 'good')));
}

// What `checkedField` says about a name.
function wrongName(what, text, known) {
  const { code, says, free } = checkName(what, text, known);
  return code && code !== 'name.same' ? { what: says, instead: free } : null;
}

function roomPage() {
  const { room, phones, pin_set: pinSet } = state.status;
  const reason = whyNotManage();
  const others = rooms().filter(({ is_shown: shown }) => !shown).map(({ name }) => name);
  return [
    h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'All rooms', goBack), grow(h('h1', { class: 'cut title' }, room), markOf(shownIn(state.status)) && word(markOf(shownIn(state.status)), 'small guest'))),
    sections('room', room, [
      ['name', 'STACK', 'Name', () => card(null, valueRow('room-name', 'Name', room, {
        blocked: guest() || reason, check: (text) => wrongName('room', text, { taken: others }), help: 'Everything in the room stays. Others join with the new name from then on.',
        save: (name) => act({ kind: 'rename', from: room, to: name, path: 'asks/arrange', body: { ask: 'rename_room', name } }),
      }), machines().some(({ facts }) => facts && /^0\.3\./.test(facts.version)) && note('Machines with murmur 0.3 show the old name until they are updated.'))],
      ['people', 'USERS_THREE', 'Who is in it', () => [
        humanSettings(state.status),
        card(null, machines().map((machine) => h('div', { key: machine.name, class: 'line' }, icon(machine.is_this ? 'DESKTOP' : 'LAPTOP', 18),
          grow(word(machine.name, 'medium'), humanBadge(machine), faint(plural(machine.agents.length, 'agent', 'agents'))),
          badge(...(machine.online ? ['CHECK_CIRCLE', 'Online', 'good'] : ['WIFI_SLASH', 'Offline', 'plain'])))),
        h('div', { class: 'line' }, icon('DEVICE_MOBILE', 18), grow(word('Phones', 'medium'), faint(phones.join(', ') || 'None'))),
        line(button('Add agents', () => openWithPin(membersEdit()), { icon: 'ROBOT', blocked: blocked() }), button('Machines and phones', () => openView('Settings'), { icon: 'GEAR' })), roomLacks() && note(`Not ready: the room needs ${roomLacks()}.`), machines().length === 1 && note(ALONE))]],
      ['safety', 'LOCK', 'Password and PIN', () => [
        card(null, h('div', { class: 'line wraps' }, grow(word('Password', 'medium'), faint('Lets a machine join as yours')),
          button('Change', () => openWithPin(roomEdit('password')), { id: 'room-password', blocked: guest() || reason, 'aria-label': 'Change the password' }))),
        pinSettings(pinSet)]],
      ['nets', 'PLUGS', 'Networks', () => netSettings()],
      ['lead', 'CROWN', 'Lead', () => mainSettings()],
      ['storage', 'FILES', 'Storage', () => storageSettings()],
      ['leave', 'SIGN_IN', 'Leave', () => card(null, note(`Takes ${thisMachine()} out of ${room}. You see what is lost before anything happens.`),
        line(button('Leave this room', () => openWithPin(leaving()), { id: 'room-leave', look: 'danger', blocked: reason })))],
    ]),
  ];
}

function leaving() {
  const { room } = state.status;
  const isLast = machines().length === 1;
  const own = thisMachine();
  const count = (machines().find((machine) => machine.is_this) || { agents: [] }).agents.length;
  return askChange({
    title: `Leave ${room}?`, on: own, yes: 'Leave the room', isDanger: true, typed: isLast && room, typedName: 'the room',
    effects: {
      title: isLast ? 'No other machine is in it, so all of it is lost:' : `What is deleted on ${own}:`,
      lines: ['Messages, clips and files of this room', count > 0 && `${plural(count, 'agent leaves', 'agents leave')} it. ${count === 1 ? 'Its Claude keeps' : 'Their Claudes keep'} running`, !isLast && 'To come back, it has to join again'].filter(Boolean),
    },
    rest: !isLast && 'the other machines keep the room and what they have.',
    run: () => act({ kind: 'leave', name: room, path: 'leave', body: { name: room } }),
  });
}

// Creating, joining and the password. `what` is one of these.
function roomEdit(what) {
  const edit = {
    kind: 'room', what, name: '', machine: what === 'password' ? '' : thisMachine(), current: '', password: '', repeated: '', address: '', found: null, chosen: null, failure: null, waiting: false, view: roomEditView, isSheet: true,
  };
  if (what === 'join') findRooms(edit);
  return edit;
}

async function findRooms(edit) {
  Object.assign(edit, { found: null, failure: null });
  try {
    const known = rooms().map(({ id }) => id);
    edit.found = (await call('find', {}, 60000)).rooms.filter(({ id }) => !known.includes(hex(id)));
    [edit.chosen] = edit.found;
  } catch (failure) {
    Object.assign(edit, { found: [], failure });
  }
  draw();
}

// An address with or without its port, or null.
function throughOf(text) {
  const [, four, six, port] = /^(?:(\d+\.\d+\.\d+\.\d+)|\[?([0-9a-f:]*:[0-9a-f:]*)\]?)(?::(\d+))?$/i.exec(text.trim().replace(/^([0-9a-f:]*:[0-9a-f:]*)$/i, '[$1]')) || [];
  return four || six ? `${four || `[${six}]`}:${port || 47800}` : null;
}

const ROOM_EDITS = {
  create: ['New room', 'Create'], join: ['Join a room', 'Join'], password: ['Change the password', 'Change password'],
};

function roomEditView(edit) {
  const { what, chosen, address: typed, found } = edit;
  const [title, label] = ROOM_EDITS[what];
  const isNew = what !== 'join';
  const wrong = {
    name: what === 'create' && wrongName('room', edit.name, { taken: rooms().map(({ name }) => name) }),
    machine: what !== 'password' && wrongName('machine', edit.machine),
    password: isNew && edit.password.length < SHORTEST && { what: `At least ${SHORTEST} characters` },
    repeated: isNew && edit.repeated !== edit.password && { what: 'The two passwords differ' },
  };
  const through = typed.trim() ? throughOf(typed) : chosen && chosen.address;
  const missing = (edit.waiting && 'Working on it') || (what === 'join' && !through && 'Choose a room or type an address')
    || Object.values(wrong).filter(Boolean).map((one) => one.what)[0] || (!edit.password && 'Enter the room password');
  const reason = blocked() || missing || null;
  edit.submit = () => {
    if (reason) return;
    const { name, machine, password, current } = edit;
    const body = {
      create: { name: name.trim(), machine: machine.trim(), password },
      join: { through, room: typed.trim() ? null : chosen && chosen.id, machine: machine.trim(), password },
      password: { new: password, current: current || null },
    }[what];
    Object.assign(edit, { failure: null, waiting: true, current: '', password: '', repeated: '' });
    edit.sent = { kind: what, name: name.trim(), path: what, patience: 90000, body };
    act(edit.sent);
  };
  const text = (key, name, options) => checkedField(`room-edit-${key}`, name, edit[key], (value) => { edit[key] = value; }, { wrong: (edit[key].trim() && wrong[key]) || null, ...options });
  const secret = (key, name, options) => text(key, name, { type: 'password', autocomplete: 'off', ...options });
  return [
    overlayTitle(title),
    h('div', { key: 'fields', class: 'scroll ask-about' },
      what === 'create' && text('name', 'Name of the room', { hint: 'home', help: 'Such as home, or the name of a client.' }),
      what === 'join' && [foundRooms(edit, found, chosen, typed),
        text('address', 'Or the address of a machine that is in it', { hint: '100.64.0.7', wrong: typed.trim() && !through ? { what: 'This is no address', why: 'It looks like 100.64.0.7. `tailscale ip` on that machine shows it.' } : null })],
      what === 'password' && !state.status.pin_set && secret('current', 'Password until now', { help: 'If you forgot it, leave this empty. A PIN can then not be set with the new one.' }),
      what !== 'password' && text('machine', `Name of ${thisMachine()} in that room`),
      secret('password', what === 'join' ? 'Password of the room' : 'New password', { help: isNew && `At least ${SHORTEST} characters. Your other machines join with it, and murmur cannot show it again.` }),
      isNew && secret('repeated', 'The same again'),
      what === 'password' && note('Machines that are in the room stay in it.'),
      edit.failure && h('div', { key: 'failure', role: 'alert' }, failureLines(edit.failure))),
    h('p', { key: 'on', class: 'line soft' }, icon('DESKTOP'), h('span', null, edit.waiting ? 'Working on it. This can take half a minute.' : `This is done on ${thisMachine()}.`)),
    overlayButtons(what === 'join' && button('I have an invitation', () => openOverlay(acceptEdit())), button(label, edit.submit, { look: 'primary', blocked: reason })),
  ];
}

const foundRooms = (edit, found, chosen, typed) => h('div', { key: 'found', class: 'lines', role: 'group', 'aria-label': 'Rooms that were found' },
  !found ? faint('Looking on your other machines') : !found.length && note('No other room was found. The machine it is on has to be on, and in the same tailnet.'),
  (found || []).map((room) => row({
    key: hex(room.id), height: 44, selected: room === chosen && !typed.trim(), 'aria-pressed': String(room === chosen && !typed.trim()),
  }, () => {
    Object.assign(edit, { chosen: room, address: '' });
    draw();
  }, icon('STACK', 18), word(room.name, 'medium'), faint(`on ${room.machine}`))),
  found && line(button('Look again', () => { findRooms(edit); draw(); }, { icon: 'ARROWS_CLOCKWISE', look: 'bare', small: true })));

Object.assign(CARD_TEXTS, {
  create: [({ name }) => `The room ${name} was not created`, ({ name }) => `The room ${name} is there. Other machines join it with its password`],
  join: [() => `${thisMachine()} did not join the room`, (_, reply) => `${thisMachine()} is in the room ${reply.name} now`],
  password: [() => 'The password is unchanged', () => 'The password is changed. Machines in the room stay in it'],
  leave: [({ name }) => `${thisMachine()} did not leave ${name}`, ({ name }) => `${thisMachine()} left ${name}`],
});
