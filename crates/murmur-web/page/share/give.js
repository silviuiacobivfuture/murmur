// The way to share a room, in four steps: who, what and where, how long, and what can go
// wrong. Nothing happens before the last one, and that needs the murmur password.

const STEPS = 4;
const TIMES = [['hour', HOUR, '1 hour'], ['hours', 8 * HOUR, '8 hours'], ['week', 7 * DAY, '7 days'], ['open', null, 'Until I end it'], ['other', null, ANOTHER]];
const SOMEBODY = ' new';

const CAN = {
  view: () => 'Sees the messages, notices and questions of your agents. You decide.',
  answer: () => 'Also allows, denies and answers. Cannot write to your agents.',
  full: () => 'Also writes to your agents, and starts, stops and changes them.',
};

const ownNames = () => machines().filter((machine) => !machine.is_foreign).map(({ name }) => name);
const others = () => state.status.humans.filter((human) => !human.is_you && human.name);

// With a name it begins at what they may do. `from` is the access that they have now.
function giving(name = null) {
  const from = (name && givenTo(name)) || null;
  const own = ownNames();
  const edit = {
    kind: 'give-access', isSheet: true, view: giveView, room: here.id || '', step: name ? 2 : 1, first: name ? 2 : 1, name: name || '', from,
    level: from ? from.level : 'view',
    // Ticked one by one. Only where there is no choice, it is made already.
    machines: new Set(from ? from.machines.filter((one) => own.includes(one)) : own.length === 1 ? own : []),
    time: from ? 'kept' : 'hours', other: '', trusted: new Set(from ? from.trusted : []),
    typed: '', password: '', failure: null, waiting: false, sent: null,
  };
  edit.submit = () => goOnGiving(edit);
  setTimeout(() => focusStep(edit));
  return edit;
}

const focusStep = (edit) => {
  if (state.overlay === edit) wantFocus({ 1: `give-person-${edit.name || (others()[0] || { name: SOMEBODY }).name}`, 2: `give-level-${edit.level}`, 3: `give-time-${edit.time}`, 4: edit.level === 'full' ? 'give-typed' : 'give-password' }[edit.step]);
};
function goToGiving(edit, step) {
  Object.assign(edit, { step, failure: null, typed: '', password: '' });
  focusStep(edit);
  draw();
}

const isSerious = ({ level }) => level !== 'view';
const isNamed = ({ name, typed }) => typed.trim().toLowerCase() === name.toLowerCase();
const millisOf = ({ time, from, other }) => {
  if (time === 'other') return readLength(other).millis;
  return time === 'kept' ? from.until && Math.max(from.until - now(), 0) : TIMES.find(([id]) => id === time)[1];
};

// What is missing before the next step, or null.
function missingIn(edit) {
  if (edit.waiting) return 'Working on it';
  if (edit.step === 1 && !edit.name) return 'Choose a person first';
  if (edit.step === 2 && !edit.machines.size) return 'Choose at least one machine';
  if (edit.step === 3 && lacksLength(edit)) return NO_LENGTH;
  if (edit.step < STEPS) return null;
  if (edit.level === 'full' && !isNamed(edit)) return `Type ${edit.name} first`;
  return edit.password ? null : 'Enter your murmur password first';
}

function goOnGiving(edit) {
  if (blocked() || missingIn(edit)) {
    // Enter in the first field goes to the next one.
    if (edit.step === STEPS && !edit.waiting && !edit.password && (edit.level !== 'full' || isNamed(edit))) wantFocus('give-password');
    return;
  }
  if (edit.name === SOMEBODY) {
    const own = state.status.humans.find((human) => human.is_you);
    withScript(sheets, ({ inviteHuman }) => openWithPin(inviteHuman(own && own.name)));
    return;
  }
  if (edit.step < STEPS) {
    goToGiving(edit, edit.step + 1);
    return;
  }
  const trusted = edit.level === 'full' ? [...edit.trusted] : [];
  const body = { ask: 'give', with: edit.name, level: edit.level, machines: [...edit.machines], millis: millisOf(edit), trusted, password: edit.password };
  edit.sent = {
    kind: 'give-access', path: 'asks/share', room: edit.room, isSecret: true, patience: 60000, body,
  };
  // It is held no longer than needed.
  Object.assign(edit, { password: '', failure: null, waiting: true });
  act(edit.sent).then((isDone) => {
    edit.sent = null;
    if (isDone || state.overlay !== edit) return;
    wantFocus('give-password');
    // On a phone it is below what can be seen.
    setTimeout(() => document.getElementById('give-failure')?.scrollIntoView?.({ block: 'nearest' }), 60);
  });
}

// One choice of a list. `type` is radio or checkbox.
const offerOf = (type, group, value, isOn, choose, label, about, more = {}) => h('label', { key: `${group} ${value}`, class: `offer ${isOn ? 'chosen' : ''}` },
  h('input', { type, id: `give-${group}-${value}`, name: `give-${group}`, checked: isOn, onchange: (event) => {
    choose(event.target.checked);
    draw();
  }, ...more }),
  h('span', { class: 'lines grow' }, h('span', { class: 'medium wrapped' }, label), about && h('span', { class: 'small soft wrapped' }, about)));
const choiceOf = (title, role, ...kids) => h('div', { key: title, class: 'ask', role, 'aria-label': title }, h('h3', { class: 'heading' }, title), ...kids);

function giveView(edit) {
  const reason = blocked() || missingIn(edit);
  const isLast = edit.step === STEPS;
  const title = edit.from ? `Change the access of ${edit.name}` : 'Share this room';
  const steps_ = STEPS - edit.first + 1;
  return [
    h('p', { key: 'step', class: 'small soft', role: 'status' }, `Step ${edit.step - edit.first + 1} of ${steps_} · room ${nameOfRoom(edit.room)}`),
    overlayTitle(title),
    h('div', { key: `body ${edit.step}`, class: 'scroll ask-about' }, { 1: personStep, 2: levelStep, 3: timeStep, 4: lastStep }[edit.step](edit)),
    h('div', { key: 'ends', class: 'line ends wraps' }, edit.step > edit.first ? button('Back', () => goToGiving(edit, edit.step - 1), { blocked: edit.waiting ? 'Working on it' : null }) : button('Cancel', closeOverlay),
      button(isLast ? giveLabel(edit) : 'Next', () => goOnGiving(edit), { look: `primary ${isLast && isSerious(edit) ? 'grave' : ''}`, blocked: reason })),
  ];
}

const FOR = { hour: 'for 1 hour', hours: 'for 8 hours', week: 'for 7 days', open: 'until you end it', kept: 'until the same time' };
const GIVES = { view: 'Let NAME view', answer: 'Let NAME view and answer', full: 'Give NAME full access' };
const giveLabel = ({ name, level, time, from, other }) => `${GIVES[level].replace('NAME', () => name)} ${time === 'other' ? `for ${(readLength(other) || { words: 'another time' }).words}` : time === 'kept' && !from.until ? FOR.open : FOR[time]}`;

function personStep(edit) {
  const own = state.status.humans.find((human) => human.is_you);
  const choose = (name) => () => Object.assign(edit, { name, from: null });
  const unnamed = state.status.humans.some((human) => !human.is_you && !human.name);
  return choiceOf('Who is it for?', 'radiogroup',
    others().map((human) => {
      const has = givenTo(human.name);
      return offerOf('radio', 'person', human.name, edit.name === human.name, () => {
        // Who has access already is changed, and not given the same again.
        Object.assign(edit, giving(human.name), { step: 1, first: 1, submit: edit.submit });
      }, human.name, `${isThere(human) ? 'Online' : 'Offline'}. ${has ? `${LEVEL_NAMES[has.level]} now` : 'In this room, own agents only'}`);
    }),
    (!own || own.is_owner) && offerOf('radio', 'person', SOMEBODY, edit.name === SOMEBODY, choose(SOMEBODY), 'Somebody new', 'You invite them first. When they are in the room, you can give them access.'),
    unnamed && note('One person in this room has no name yet. They must choose one first.'),
    !others().length && own && !own.is_owner && note('Nobody else with a name is in this room. Only its owner can invite people.'));
}

function levelStep(edit) {
  const agents = (name) => machines().find((machine) => machine.name === name);
  const tick = (set, value) => (isOn) => (isOn ? set.add(value) : set.delete(value));
  return [
    choiceOf(`What may ${edit.name} do?`, 'radiogroup', LEVELS.map((level) => offerOf('radio', 'level', level, edit.level === level, () => { edit.level = level; }, LEVEL_NAMES[level], CAN[level]()))),
    note('Never: your other rooms, password, PIN, clipboard, machine settings, SSH and terminals.'),
    choiceOf('On which machines?', 'group', ownNames().map((name) => {
      const machine = agents(name);
      return offerOf('checkbox', 'machine', name, edit.machines.has(name), tick(edit.machines, name), name, `${plural(machine.agents.length, 'agent', 'agents')}${machine.online ? '' : ', offline now'}`);
    }), !ownNames().length && note('No machine of yours is in this room.'), note('A machine that you add to the room later is not included.')),
  ];
}

const ASKED = {
  start_unasked: 'It starts the way it ran before, also without questions if it ran so.',
  looser_policy: 'So that messages reach an agent with fewer questions.',
  remove_agent: 'It leaves the room.',
};
function timeStep(edit) {
  const keep = (danger) => (isOn) => (isOn ? edit.trusted.delete(danger) : edit.trusted.add(danger));
  const times = [...(edit.from ? [['kept', null, edit.from.until ? `As it is now, until ${endOfAccess(edit.from.until)}` : 'As it is now, until I end it']] : []), ...TIMES.filter(([id]) => !(edit.from && !edit.from.until && id === 'open'))];
  return [
    choiceOf('For how long?', 'radiogroup', times.map(([id, millis, label]) => offerOf('radio', 'time', id, edit.time === id, () => { edit.time = id; }, millis ? `${label}, until ${endOfAccess(now() + millis)}` : label)), edit.time === 'other' && lengthField(edit)),
    note('You can end it at any time.'),
    edit.level === 'full' && choiceOf('These still ask you', 'group',
      Object.entries(ASKED).map(([danger, about]) => offerOf('checkbox', 'asks', danger, !edit.trusted.has(danger), keep(danger), ASKS[danger],
        edit.trusted.has(danger) ? `${edit.name} does this without you.${danger === 'start_unasked' ? ` ${about}` : ''}` : about))),
  ];
}

const sentence = (text) => text.charAt(0).toUpperCase() + text.slice(1).replace(/\.$/, '');

// What they can do in the worst case, in the words of what it is.
function warningOf({ name, level, machines: chosen }) {
  const where = [...chosen].join(' and ');
  if (level === 'view') return ['What you share', [`${name} can read all messages of these agents, also the older ones.`, `What ${name} read cannot be taken back.`]];
  if (level === 'answer') {
    return ['This is a high risk', [`Your agents work with your user account on ${where}. If ${name} allows a command, it runs there.`, 'A command can read, change and delete your files, also outside the project.', 'What an agent did or sent cannot be taken back.']];
  }
  return ['This is a high risk', [`Your agents work with your user account on ${where}. ${name} can tell them what to do.`, `So ${name} can read and change what your agents can, also outside the project.`, 'What an agent read or sent cannot be taken back.']];
}

function lastStep(edit) {
  const [title, lines] = warningOf(edit);
  const { failure } = edit;
  const shown = failure && giveRefusal(failure, edit.name);
  return [
    h('div', { key: 'warning', class: isSerious(edit) ? 'grave-about' : 'well calm-about', role: 'note' }, h('p', { class: 'line strong' }, icon(isSerious(edit) ? 'WARNING' : SIGN, 20, 'own'), title), lines.map((text) => h('p', { class: 'wrapped' }, text))),
    h('div', { key: 'reach', class: 'lines small soft' }, h('p', { class: 'medium' }, 'In reach:'), [...edit.machines].map((name) => {
      const { agents } = machines().find((machine) => machine.name === name) || { agents: [] };
      const folders = [...new Set(agents.map(({ folder }) => folder).filter(Boolean))];
      return h('p', { class: 'wrapped' }, `${name}: ${plural(agents.length, 'agent', 'agents')}${folders.length ? `, ${folders.length === 1 ? 'folder' : 'folders'} ${folders.map((folder) => oneLine(folder, 80)).join(', ')}` : ''}`);
    })),
    edit.level === 'full' && checkedField('give-typed', `Type the name of the person: ${edit.name}`, edit.typed, (value) => { edit.typed = value; }, { wrong: edit.typed.trim() && !edit.name.toLowerCase().startsWith(edit.typed.trim().toLowerCase()) ? { what: `This is not ${edit.name}` } : null }),
    checkedField('give-password', 'Your murmur password', edit.password, (value) => { edit.password = value; }, { type: 'password' }),
    !hasPassword() && h('div', { key: 'none', class: 'line wraps' }, icon('WARNING', 16, 'warn'), h('span', { class: 'wrapped grow' }, 'You have no murmur password yet. Choose one first.'), button('Open the settings', () => {
      closeOverlay();
      openPassword();
    })),
    shown && h('div', { key: 'failure', id: 'give-failure', role: 'alert' }, shown === failure ? failureLines(shown)
      : [h('p', { class: 'problem' }, `${sentence(shown.message)}.`), note(`${sentence(shown.why)}. ${sentence(shown.fix)}.`)]),
  ];
}
