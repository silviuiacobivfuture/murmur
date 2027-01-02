// People on the same net who share no room with this Human: what each shows, and the
// requests to join a room or for an agent. All of it is off until the Human turns it on.
// What others say of themselves is only ever shown as text, and never as checked.

const newAround = () => ({ mine: null, status: null, room: '', people: null, silent: 0, looking: false, failure: null, at: 0 });
const around = newAround();
const aroundCall = (ask, more = {}, patience = 25000, room = here.id || '') => call('asks/people', { ask: 'around', around: ask, ...more }, patience, room);

// It asks again with each news, and now and then while a request waits.
async function loadAround() {
  const room = here.id || '';
  const isOld = Date.now() - around.at > 5000 && (around.mine?.asked || []).some(({ state: now_ }) => ['waits', 'away', 'coming'].includes(now_));
  if (around.room === room && around.status === state.status && !isOld) return;
  Object.assign(around, { status: state.status, at: Date.now(), ...(around.room === room ? {} : { room, mine: null }) });
  const before = JSON.stringify([around.mine, around.failure]);
  try {
    const { around: { mine } } = await aroundCall('mine');
    Object.assign(around, { mine, failure: null });
  } catch (failure) {
    around.failure = failure;
  }
  if (JSON.stringify([around.mine, around.failure]) !== before) draw();
}

async function lookAround() {
  if (around.looking) return;
  Object.assign(around, { looking: true, failure: null });
  draw();
  try {
    const { around: { found } } = await aroundCall('look', {}, 40000);
    Object.assign(around, { people: found.people, silent: found.silent });
  } catch (failure) {
    around.failure = failure;
  }
  around.looking = false;
  draw();
}

function aroundAgain() {
  around.status = null;
  loadInbox();
  draw();
}
const aroundAct = (kind, ask, body, more = {}) => ({ kind, path: 'asks/people', room: here.id || '', body: { ask: 'around', around: ask, ...body }, after: aroundAgain, ...more });

Object.assign(CARD_TEXTS, {
  'find-me': [() => 'What others see did not change', ({ body }) => (body.name ? `Others on your net can see the name ${body.name} now` : 'Others on your net do not see your name any more')],
  'show-room': [() => 'What others see did not change', ({ body }) => (body.shown ? 'Others on your net can see this room now' : 'Others on your net do not see this room any more')],
  'ask-join': [({ name }) => `The owner of ${name} did not get your request`, ({ name }) => `You asked to join ${name}. The owner has 7 days to answer`],
  'ask-net': [({ name }) => `${name} did not get your request`, ({ name }) => `You asked ${name} for an agent. They have 1 day to answer`],
  'net-back': [() => 'The request is still there', () => 'The request is gone'],
  'net-enter': [({ name }) => `${thisMachine()} did not enter the room ${name}`, ({ name }) => `${thisMachine()} is in the room ${name} now`],
  'net-yes': [({ name }) => `${name} did not get your yes`, ({ name, home }) => (home ? `${thisMachine()} is in the room ${home} now. Choose the agent in the Inbox` : `${name} can enter this room now, for 1 day`)],
  'net-no': [({ name }) => `${name} did not get your answer`, ({ name, body }) => `You said no to ${name}${body.block ? ', and get no more requests from them' : ''}`],
  'net-unblock': [() => 'They are still blocked', () => 'They can ask you again'],
});

const NAME_SHOWN = 'Everybody on your net who uses murmur can then see this name, and ask you for an agent. They see no agent, no machine name and no message. You decide about each request.';
const ROOM_SHOWN = 'Everybody on your net who uses murmur can then see the name of this room, its description and your name. They can ask to join. They see nothing of what is in the room. You decide about each request.';
const ownName = () => (state.status?.humans || []).find((human) => human.is_you)?.name || '';
const nameField = (edit, label, help) => checkedField('around-name', label, edit.name, (value) => { edit.name = value; }, { help, maxlength: 64 });

function showingMe() {
  const edit = wishForm({
    title: 'Let people on your net find you?', room: here.id || '', name: ownName(), label: () => 'Show my name', missing: () => (edit.name.trim() ? null : 'Enter a name first'),
    body: () => [note(NAME_SHOWN), nameField(edit, 'The name that they see')],
    send: () => sendWish(edit, aroundAct('find-me', 'find_me', { name: edit.name.trim() })),
  });
  wantFocus('around-name');
  return edit;
}

function showingRoom() {
  const edit = wishForm({
    title: `Show the room ${state.status.room} on your net?`, room: here.id || '', label: () => 'Show this room', missing: () => null,
    body: () => [note(ROOM_SHOWN)],
    send: () => sendWish(edit, aroundAct('show-room', 'show_room', { shown: true })),
  });
  return edit;
}

// It is turned on in a sheet, which says what others then see, and off at once.
const shownLine = (id, title, isOn, says, turnOn, turnOff) => h('div', { key: id, class: 'line top wraps' },
  h('div', { class: 'lines grow' }, h('span', { class: 'medium' }, title), h('span', { class: 'small soft wrapped' }, says)),
  button(isOn ? 'Turn off' : 'Turn on', isOn ? turnOff : turnOn, { blocked: blocked(), 'aria-label': `${title}: it is ${isOn ? 'on' : 'off'}. Turn it ${isOn ? 'off' : 'on'}` }));

function asksJoin(one, room) {
  const edit = wishForm({
    title: `Ask to join ${clean(room.name)}`, room: here.id || '', name: ownName(), why: '', label: () => 'Ask',
    missing: () => (!edit.name.trim() ? 'Enter your name first' : edit.why.trim() ? null : 'Say why you want to join first'),
    body: () => [
      note(`${personOf(room.owner || one.name)} reads your name and your reason. If they say yes, you can enter the room here. There is no code to type.`),
      nameField(edit, 'Your name in that room'), textOf_(edit, 'wish-why', 'Why do you want to join?', 'For example: I do the tests for the shop'),
    ],
    send: () => sendWish(edit, aroundAct('ask-join', 'ask_join', { address: one.address, machine: one.machine, room, name: edit.name.trim(), why: edit.why.trim() }, { name: clean(room.name), patience: 40000 })),
  });
  wantFocus(edit.name ? 'wish-why' : 'around-name');
  openOverlay(edit);
}

const passwordOf = (edit) => [checkedField('around-password', 'Your murmur password', edit.password, (value) => { edit.password = value; }, { type: 'password' }),
  !hasPassword() && note('You have no murmur password yet. Choose one in Settings, under Password.')];
// It is held no longer than needed.
function takePassword(edit) {
  const { password } = edit;
  edit.password = '';
  return password;
}

function asksAgent(one) {
  const name = clean(one.name);
  const edit = wishForm({
    title: `Ask ${name} for an agent`, room: here.id || '', why: '', time: 'open', password: '', label: () => 'Ask',
    missing: () => (!edit.why.trim() ? 'Say what the agent is for first' : lacksLength(edit) ? NO_LENGTH : edit.password ? null : 'Enter your murmur password first'),
    body: () => [
      note(`${name} gets an invitation to your room ${state.status.room}. If they say yes, they enter it, and then choose the agent and what you can do with it.`),
      h('p', { key: 'who', class: 'small wrapped' }, whoseIt(one.account || one.address)),
      textOf_(edit, 'wish-why', 'What do you need the agent for?', 'For example: to check my plan for the shop'), timesOf(edit), ...passwordOf(edit),
    ],
    send: () => {
      const body = { address: one.address, machine: one.machine, of: one.name, why: edit.why.trim(), millis: timeIn(edit), password: takePassword(edit) };
      sendWish(edit, aroundAct('ask-net', 'ask_agent', body, { name, isSecret: true, patience: 60000 }));
    },
  });
  wantFocus('wish-why');
  openOverlay(edit);
}

const whoseIt = (source) => `Nobody checked this name. The net says: ${clean(source)}`;

function entering(asked) {
  const name = clean(asked.room);
  const edit = wishForm({
    title: `Enter the room ${name}?`, room: here.id || '', name: thisMachine() || '', label: () => 'Enter the room', missing: () => (edit.name.trim() ? null : 'Enter a name first'),
    body: () => [note('The others there see your name, this machine and its agents that you enable there. Your other rooms stay as they are.'), nameField(edit, 'The name of this machine in that room')],
    send: () => sendWish(edit, aroundAct('net-enter', 'enter', { id: asked.id, machine: edit.name.trim() }, { name, patience: 90000 })),
  });
  return edit;
}
