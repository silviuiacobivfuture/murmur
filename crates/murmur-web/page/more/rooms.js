// All rooms of the machine that serves this page, and making or joining one. The
// page of a room is in the folder room. Only the room that is shown is known in full, so
// opening one shows it.

function roomsView() {
  if (state.opened && state.status.room) return lateView(roomScript, 'roomPage');
  const reason = whyNotManage();
  return [
    header('Rooms', isNarrow() ? '' : 'A room connects your machines and their agents',
      button('Join a room', () => openWithPin(roomEdit('join')), { icon: 'SIGN_IN', blocked: reason, bareIcon: isPhone() }),
      button('New room', () => openWithPin(roomEdit('create')), { icon: 'PLUS', blocked: reason, bareIcon: isPhone() })),
    column('rooms', null, h('div', { key: 'read', class: 'read' }, block({ class: 'rows' }, rooms().map(roomEntry)),
      !rooms().length && roomEntry({ id: here.id, name: state.status.room, is_own: true, is_shown: true, machines: machines().length, online: machines().filter(({ online }) => online).length, agents: allAgents(), waiting: 0, pin_set: state.status.pin_set, is_ready: !roomNow().lacks.length, brief: { lead: state.status.lead, approval: roomNow().approval, tasks: roomNow().tasks, net: state.status.net } }),
      sharedPart('sharedRows', true),
      reason && note(`${reason}: making, joining or leaving a room, its name and its password.`),
      latePart(shareScript, 'aroundPart'),
      note('Most people need one room. Make another one to keep work apart, or to work with a colleague.'),
      rooms().length > 1 && note(isPhone() ? 'To move an agent, hold it for a moment and drag it to another room.' : 'To move an agent, drag it to another room, or press M.')), latePart(mapScript, 'mapPart', viewWidth())),
  ];
}

// How a room works, as far as this machine knows it.
function briefOf({ brief, is_shown: isShown }) {
  if (!brief) return null;
  const { lead, approval, tasks, net } = brief;
  const who = !lead ? 'nobody' : (isShown ? titleOf(at(lead)) : lead.agent);
  return `Lead: ${who} · Approvals: ${policyWord(approval, 'not set')} · Tasks: ${tasks ? 'on' : 'off'} · ${net ? `only on ${net}` : 'any network'}`;
}

// All of them if they are known, or else those of this machine.
function agentsOf({ members = [], agents, is_shown: isShown }) {
  const all = isShown ? allAgents().length : members.reduce((sum, machine) => sum + machine.agents.length, 0);
  if (isShown || members.length) return all ? plural(all, 'agent', 'agents') : 'No agent yet';
  return agents.length ? `${plural(agents.length, 'agent', 'agents')} on this machine` : 'No agent on this machine';
}

// A button cannot be in the card, which is a button itself.
const roomEntry = (room) => h('div', { key: room.id || 'only', class: 'line room-entry' }, roomCard(room),
  iconButton('PLUS', `New agent in ${room.name}`, () => startIn(room.id), { blocked: blocked() || whyNotGo(room.id) }));

function roomCard(room) {
  const mark = markOf(room);
  const lines = [[onlineOf(room), agentsOf(room)].join(' · '), briefOf(room)].filter(Boolean);
  const reason = whyNotGo(room.id);
  const states = [
    typeof room.is_ready === 'boolean' && (room.is_ready ? ['CHECK_CIRCLE', 'Ready', 'good'] : ['WARNING', 'Not ready', 'warn']),
    typeof room.pin_set === 'boolean' && (room.pin_set ? ['LOCK', 'PIN', 'plain'] : ['LOCK_OPEN', 'No PIN', 'warn']),
    room.waiting > 0 && ['BELL_RINGING', `${room.waiting} waiting`, 'warn'],
    room.is_shown && rooms().length > 1 && ['CHECK', 'Shown', 'plain'],
  ].filter(Boolean);
  return row({
    key: room.id, height: null, class: 'row bleed room-card', leads: true, 'data-item': '', name: [`Open ${room.name}`, mark || 'yours', ...states.map(([, text]) => text), ...lines].join(', '),
    'aria-disabled': reason ? 'true' : null, tip: reason, 'data-why': reason ? '' : null,
  }, reason ? null : () => openRoom(room.id), icon('STACK', 20, mark ? 'guest' : 'plain'),
  h('span', { class: 'lines grow' }, h('span', { class: 'line' }, word(room.name, 'heading'), mark ? word(mark, 'small guest') : faint('yours')),
    lines.map((text) => h('span', { class: 'small soft two-lines' }, text)),
    states.length > 0 && h('span', { class: 'states' }, states.map((one) => badge(...one)))));
}

// Creating, joining and the password. `what` is one of these.
function roomEdit(what) {
  const edit = {
    kind: 'room', what, name: '', machine: what === 'password' ? '' : thisMachine(), current: '', password: '', repeated: '', from: {}, fresh: '', again: '', address: '', found: null, silent: 0, chosen: null, failure: null, waiting: false, view: roomEditView, isSheet: true,
  };
  if (what === 'join') findRooms(edit);
  if (what === 'create') {
    loadDefaults();
    findTemplates(edit);
  }
  return edit;
}

// A new room can begin with one of this room. Without any there is nothing to choose.
async function findTemplates(edit) {
  try {
    edit.templates = (await call('asks/room', { ask: 'templates' })).templates.map(({ template }) => template);
  } catch {
    edit.templates = [];
  }
  draw();
}

const beginWith = (template) => (room) => act({ kind: 'begin', name: template.name, room, path: 'asks/room', body: { ask: 'begin_with', template } });

function templateChoice(edit) {
  const { templates = [], template } = edit;
  const options = [[null, 'No template', 'The room begins empty.'], ...templates.map((one) => [one, one.name, oneLine(one.about, 200)])];
  const name = template ? template.name : 'No template';
  return templates.length > 0 && setting('Template', 'Its texts, roles and settings. Each setting waits for your yes.', menuButton('room-edit-template', `Template: ${name}`, name, options, template || null, (one) => {
    edit.template = one;
    draw();
  }));
}

async function findRooms(edit) {
  Object.assign(edit, { found: null, failure: null });
  try {
    const known = rooms().map(({ id }) => id);
    const { rooms: all, silent = [] } = await call('find', {}, 60000);
    edit.silent = silent.length;
    edit.found = all.filter(({ id }) => !known.includes(hex(id)));
    [edit.chosen] = edit.found;
  } catch (failure) {
    Object.assign(edit, { found: [], failure });
  }
  draw();
}

const ROOM_EDITS = {
  create: ['New room', 'Create'], join: ['Join a room', 'Join'], password: ['Change your murmur password', 'Change password'],
};

function roomEditView(edit) {
  const { what, chosen, address: typed, found } = edit;
  const [title, label] = ROOM_EDITS[what];
  const isCreate = what === 'create';
  // What a new room begins with can be there already.
  const isNew = what === 'password' || (isCreate && !hasPassword());
  const pin = firstFrom(edit, 'pin');
  const isNewPin = isCreate && pin === 'new';
  const wrong = {
    name: what === 'create' && wrongName('room', edit.name, { taken: rooms().map(({ name }) => name) }),
    machine: what !== 'password' && wrongName('machine', edit.machine),
    password: isNew && edit.password.length < SHORTEST && { what: `At least ${SHORTEST} characters` },
    repeated: isNew && edit.repeated !== edit.password && { what: 'The two passwords differ' },
    fresh: isNewPin && !edit.fresh && { what: 'Enter the new PIN' },
    again: isNewPin && edit.again !== edit.fresh && { what: 'The two new PINs differ' },
  };
  const through = typed.trim() ? throughOf(typed) : chosen && chosen.address;
  const missing = (edit.waiting && 'Working on it') || (what === 'join' && !through && 'Choose a room or type an address')
    || Object.values(wrong).filter(Boolean).map((one) => one.what)[0] || (what === 'password' && hasPassword() && !edit.current && 'Enter the password until now') || (what === 'join' && !edit.password && 'Enter your murmur password');
  const reason = blocked() || missing || null;
  edit.submit = () => {
    if (reason) return;
    const { name, machine, password, current, fresh } = edit;
    const body = {
      create: { name: name.trim(), machine: machine.trim(), password: isNew ? password : null, pin: isNewPin ? { new: fresh } : pin },
      join: { through, room: typed.trim() ? null : chosen && chosen.id, machine: machine.trim(), password },
      password: { new: password, current: current || null },
    }[what];
    Object.assign(edit, { failure: null, waiting: true, current: '', password: '', repeated: '', fresh: '', again: '' });
    edit.sent = { kind: what, name: name.trim(), path: what, patience: 90000, body, begin: isCreate && edit.template && beginWith(edit.template) };
    act(edit.sent);
  };
  const text = (key, name, options) => checkedField(`room-edit-${key}`, name, edit[key], (value) => { edit[key] = value; }, { wrong: (edit[key].trim() && wrong[key]) || null, ...options });
  const secret = (key, name, options) => text(key, name, { type: 'password', autocomplete: 'off', ...options });
  const newPassword = [secret('password', 'New murmur password', { help: `At least ${SHORTEST} characters. You type it to log in, and once on each new machine. murmur cannot show it again.` }), secret('repeated', 'The same again')];
  return [
    overlayTitle(title),
    h('div', { key: 'fields', class: 'scroll ask-about' },
      what === 'create' && text('name', 'Name of the room', { hint: 'home', help: 'Such as home, or the name of a client.' }),
      what === 'join' && [foundRooms(edit, found, chosen, typed),
        text('address', 'Or the address of a machine that is in it', { hint: '100.64.0.7', wrong: typed.trim() && !through ? { what: 'This is no address', why: 'It looks like 100.64.0.7. `tailscale ip` on that machine shows it.' } : null })],
      what === 'password' && hasPassword() && secret('current', 'Password until now', { help: 'If you forgot it, choose "Forgot the password" in Settings.' }),
      what !== 'password' && text('machine', `Name of ${thisMachine()} in that room`),
      isCreate ? [isNew && newPassword, firstChoice(edit, 'pin', secret('fresh', 'New PIN'), secret('again', 'New PIN again'))]
        : what === 'join' ? secret('password', 'Murmur password there') : newPassword,
      isCreate && templateChoice(edit),
      what === 'password' && note('It counts for all your machines and rooms.'),
      edit.failure && h('div', { key: 'failure', role: 'alert' }, failureLines(edit.failure))),
    h('p', { key: 'on', class: 'line soft' }, icon('DESKTOP'), h('span', null, edit.waiting ? 'Working on it. This can take half a minute.' : `This is done on ${thisMachine()}.`)),
    overlayButtons(what === 'join' && button('I have an invitation', () => withScript(sheets, ({ acceptEdit }) => openOverlay(acceptEdit()))), button(label, edit.submit, { look: 'primary', blocked: reason })),
  ];
}

const foundRooms = (edit, found, chosen, typed) => h('div', { key: 'found', class: 'lines', role: 'group', 'aria-label': 'Rooms that were found' },
  !found ? faint('Looking on your other machines') : !found.length && note('murmur found no other room. The machine of that room must be on, and in the same tailnet.'),
  (found || []).map((room) => row({
    key: hex(room.id), height: 44, selected: room === chosen && !typed.trim(), 'aria-pressed': String(room === chosen && !typed.trim()),
  }, () => {
    Object.assign(edit, { chosen: room, address: '' });
    draw();
  }, icon('STACK', 18), word(room.name, 'medium'), faint(`on ${room.machine}`))),
  found && edit.silent > 0 && note(`${plural(edit.silent, 'machine', 'machines')} did not answer. Turn on the one with your room, then look again.`),
  found && line(button('Look again', () => { findRooms(edit); draw(); }, { icon: 'ARROWS_CLOCKWISE', look: 'bare', small: true })));

Object.assign(CARD_TEXTS, {
  begin: [() => 'The room is there, but without the template', ({ name }) => `The room has the texts of ${name} now`],
  create: [({ name }) => `The room ${name} was not created`, ({ name }) => `The room ${name} is there. Your other machines find it when you join a room there`],
  join: [() => `${thisMachine()} did not join the room`, (_, reply) => `${thisMachine()} is in the room ${reply.name} now`],
  password: [() => 'The password is unchanged', () => 'Your murmur password is changed, for all your machines'],
});
