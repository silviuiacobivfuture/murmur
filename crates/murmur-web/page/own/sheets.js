// What needs the murmur password itself: a machine that goes, one that comes, its rooms,
// and a forgotten password. What is typed is held only while this is open.

// `what` is remove, forgot, find, rooms, in, or gone after a machine was removed.
function makeSheet(what, more) {
  const sheet = {
    kind: 'own', what, password: '', current: '', repeated: '', machine: thisMachine(), address: '', humans: null, silent: 0, chosen: null, rooms: null, wanted: new Set(), missed: [], failure: null, waiting: false, view: sheetView, isSheet: true, ...more,
  };
  if (what === 'find') findHumans(sheet);
  if (what === 'rooms') findOwnRooms(sheet);
  return sheet;
}
OVERLAY_FOCUS.own = ({ what }) => (['remove', 'forgot', 'in'].includes(what) ? 'own-password-field' : null);

async function findHumans(sheet) {
  sheet.humans = null;
  await askOwn(sheet, 'find', { ask: 'find' }, ({ humans, silent = [] }) => Object.assign(sheet, { humans, silent: silent.length, chosen: humans[0] || null }));
  sheet.humans ||= [];
  draw();
}

async function findOwnRooms(sheet) {
  sheet.rooms = null;
  await askOwn(sheet, 'rooms', { ask: 'rooms' }, ({ rooms: all }) => { sheet.rooms = all; });
  sheet.rooms ||= [];
  draw();
}

// The answer belongs to the sheet. If that was closed, it is told as any other result.
async function askOwn(sheet, own, body, then) {
  Object.assign(sheet, { failure: null, waiting: !['find', 'rooms'].includes(own) });
  const isOpen = () => state.overlay === sheet;
  draw();
  try {
    const reply = await call('asks/login', body, 90000);
    if (isOpen() || !OWN_TEXTS[own][1]) then(reply);
    else addDone(OWN_TEXTS[own][1]);
  } catch (failure) {
    if (isOpen() || !OWN_TEXTS[own][1]) Object.assign(sheet, { failure, password: '' });
    else addProblem(OWN_TEXTS[own][0], failure);
  }
  sheet.waiting = false;
  await load();
  draw();
}

const isOpenRoom = ({ state: now }) => now === 'open' || now === 'away' || Boolean(now.failed);

const SHEETS = {
  remove: ({ machine }) => [`Remove ${machine} everywhere?`, 'Remove everywhere'],
  forgot: () => ['Choose a new password', 'Choose'],
  find: () => ['Join your other machines', 'Join'],
  rooms: () => [`Rooms on ${thisMachine()}`, 'Come in'],
  in: () => ['Enter the password from before', 'Continue'],
};

// What would be sent, or the first thing that is wrong or missing.
function sheetAsk(sheet) {
  const { what, password, current, repeated, machine, wanted } = sheet;
  const has = password ? null : 'Enter your murmur password first';
  if (what === 'remove') return [has, 'remove', { ask: 'remove', machine, password }, ({ missed = [] }) => openOverlay(makeSheet('gone', { machine, missed }))];
  if (what === 'in') return [has, 'in', { ask: 'in', password }, () => toldAs('in')];
  if (what === 'forgot') return [(password.length < SHORTEST && `At least ${SHORTEST} characters`) || (password !== repeated && 'The two passwords differ'), 'forgot', { ask: 'forgot', new: password }, () => toldAs('forgot')];
  if (what === 'rooms') {
    return [!wanted.size ? 'Choose a room first' : has, 'enter', { ask: 'enter', rooms: sheet.rooms.filter(({ id }) => wanted.has(hex(id))).map(({ id }) => id), password }, ({ rooms: all }) => Object.assign(sheet, { rooms: all, wanted: new Set() })];
  }
  const through = sheet.address.trim() ? throughOf(sheet.address) : sheet.chosen && sheet.chosen.address;
  const wrong = wrongName('machine', machine);
  return [(!through && 'Choose a machine or type an address') || (wrong && wrong.what) || (hasPassword() && !current && 'Enter the password of this machine first') || (!password && 'Enter the password of the other machines first'),
    'join', { ask: 'join', through, machine: machine.trim(), password, current: current || null }, () => openOverlay(makeSheet('rooms', { password }))];
}

function toldAs(own) {
  state.overlay = null;
  addDone(OWN_TEXTS[own][1]);
}

function sheetView(sheet) {
  const { what, machine, password } = sheet;
  if (what === 'gone') return goneView(sheet);
  const [title, label] = SHEETS[what](sheet);
  const [missing, own, body, then] = sheetAsk(sheet);
  const reason = blocked() || (sheet.waiting ? 'Working on it' : missing) || null;
  const isDone = what === 'rooms' && sheet.rooms && !sheet.rooms.some(isOpenRoom);
  sheet.submit = () => {
    if (isDone || reason) return;
    // The rooms are chosen with the same password, right after it was shown.
    Object.assign(sheet, { password: what === 'find' ? password : '', current: '', repeated: '' });
    askOwn(sheet, own, body, then);
  };
  const about = {
    remove: () => [note(`${machine} leaves every room, and is not one of your machines any more. It keeps what it already received.`), secretField(sheet, 'password', 'Murmur password')],
    in: () => [note('Your password changed while this machine was off. Enter the one from before the change, and this machine takes the new one.'), secretField(sheet, 'password', 'Murmur password from before')],
    forgot: () => forgotFields(sheet),
    find: () => findFields(sheet),
    rooms: () => roomFields(sheet),
  }[what];
  return [
    overlayTitle(title),
    h('div', { key: 'fields', class: 'scroll ask-about' }, about(),
      sheet.failure && h('div', { key: 'failure', role: 'alert' }, failureLines(sheet.failure))),
    h('p', { key: 'on', class: 'line soft' }, icon('DESKTOP'), h('span', null, sheet.waiting ? 'Working on it. This can take half a minute.' : `This is done on ${thisMachine()}.`)),
    isDone ? h('div', { class: 'line ends' }, button('Done', closeOverlay, { look: 'primary' }))
      : overlayButtons(button(label, sheet.submit, { look: what === 'remove' ? 'danger' : 'primary', blocked: reason })),
  ];
}

const secretField = (sheet, key, label, wrong = null) => checkedField(`own-${key}-field`, label, sheet[key], (value) => { sheet[key] = value; }, { type: 'password', autocomplete: 'off', wrong: sheet[key] && wrong ? { what: wrong } : null });

const forgotFields = (sheet) => [
  note('It counts after 24 hours, and all your machines show that it waits. Until then you can stop it on each of them. So nobody who sits here for a minute can take murmur from you.'),
  secretField(sheet, 'password', 'New murmur password', sheet.password.length < SHORTEST && `At least ${SHORTEST} characters`),
  secretField(sheet, 'repeated', 'The same again', sheet.repeated !== sheet.password && 'The two passwords differ'),
  note('Leave murmur running until then, on this machine at least.'),
];

// After it: the password is the next question, if somebody else has the machine.
const goneView = ({ machine, missed }) => [
  overlayTitle(`${machine} is removed`),
  h('div', { key: 'gone', class: 'scroll ask-about' }, badge('CHECK_CIRCLE', `${machine} left all your machines and rooms`, 'good'),
    missed.map((room) => note(`In the room ${room} a machine has the same name, and murmur does not know if it is this one. If it is, open that room and remove it there.`)),
    note(`If somebody else may have ${machine}, change your password now. They can try to guess the one of now, without limits.`)),
  h('div', { class: 'line ends' }, button('Close', closeOverlay), button('Change the password', choosePassword, { look: 'primary' })),
];
