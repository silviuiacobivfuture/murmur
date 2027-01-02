// The one password of the Human, and the machines that take it, as part of the settings.
// The PIN of a room is on the page of that room. The page is no place where the Human
// logs in, since they signed in, so it has nothing about that.

const loginNow = () => state.status.login;
const ownSheet = (what, more) => openWithPin(makeSheet(what, more));

// Asks for something that is about this computer, and says what came of it.
const actOwn = (own, body) => act({ kind: 'own', own, path: 'asks/login', body });

function ownSettings() {
  const info = loginNow();
  if (!info) return note('This machine does not know it yet.');
  const reason = whyNotManage();
  return block({ key: 'own', class: 'state-lines' }, passwordLine(info), reason && reason !== blocked() && note(`${reason}.`), waitLines(info), machineLines(info));
}

function passwordLine({ has_password: isSet }) {
  if (!isSet) {
    return [
      stateLine('Password', badge('LOCK_OPEN', 'None yet', 'warn'), button('Choose one', choosePassword, { id: 'own-password', look: 'primary', blocked: whyNotManage(), 'aria-label': 'Choose your murmur password' })),
      note('You were only invited to rooms so far. A password makes your machines one group, and lets you have rooms of your own.'),
    ];
  }
  const options = [['change', 'Change the password', 'You type the one of now first.', 'LOCK'], ['forgot', 'Forgot the password', 'A new one counts after 24 hours.', 'CLOCK']];
  return stateLine('Password', badge('CHECK', 'Set', 'plain'),
    menuButton('own-password', 'Change the password', 'Change', options.map((one) => [...one, whyNotManage()]), null, (what) => (what === 'change' ? choosePassword() : ownSheet('forgot')), null, true));
}

const choosePassword = () => withScript(lazy, ({ roomEdit }) => openWithPin(roomEdit('password')));

// As a badge, but on a phone it can need two lines.
const warned = (title) => h('span', { class: 'badge warn', css: { 'align-items': 'flex-start' } }, icon('WARNING', 16, 'warn'), h('span', { css: { 'white-space': 'normal' } }, title));

function waitLines({ forgotten = [], is_behind: isBehind, others = [], guessed }) {
  const one = (title, about, name, run) => h('div', { key: title, class: 'lines', css: { margin: '8px 0' } }, warned(title), note(about), line(button(name, run, { blocked: blocked(), 'aria-label': `${name}: ${title}` })));
  return [
    forgotten.map(({ machine, counts_at: at }) => one(`A new password was chosen on ${machine}`, `It counts from ${exact(at)}. Until then the one of now stays. If you did not do that, or if you remember the old one, stop it.`, 'Stop it', () => actOwn('stop', { ask: 'stop' }))),
    isBehind && one('Your password changed on another machine', 'This machine was off then, and cannot know if that was you. Enter the password from before the change here, and it takes the new one.', 'Enter it', () => ownSheet('in')),
    others.map((machine) => one(`${machine} has another password`, `Your machines should have one together. This machine can take the one of ${machine}. Or do the same there, if the one of here is right.`, 'Take its password', () => ownSheet('find'))),
    guessed && h('div', { key: 'guessed', class: 'lines', css: { margin: '8px 0' } }, warned(`Somebody tries passwords on ${guessed.machine}`), note(`The last wrong one came from ${guessed.from} at ${exact(guessed.at)}. Each further one has to wait longer. If it was none of your machines, take that computer off your network.`)),
  ];
}

function machineLines({ has_password: isSet, machines: all = [] }) {
  const mark = ({ is_this: isThis, online }) => (isThis ? badge('DESKTOP', 'This machine', 'accent') : online ? badge('DESKTOP', 'Online', 'good') : badge('WIFI_SLASH', 'Offline', 'plain'));
  return [
    all.length > 0 && h('h3', { key: 'machines', class: 'medium' }, 'Your machines'),
    all.map((machine) => stateLine(machine.name, mark(machine), !machine.is_this && button('Remove', () => ownSheet('remove', { machine: machine.name }), { blocked: whyNotManage(), 'aria-label': `Remove ${machine.name} everywhere` }),
      !machine.is_this && button('Lost', () => withScript(backupScript, ({ lost }) => lost(machine.name)), { blocked: whyNotManage(), 'aria-label': `This machine is lost: ${machine.name}` }))),
    h('div', { key: 'more', class: 'line wraps' },
      button('Choose rooms', () => ownSheet('rooms'), { id: 'own-rooms', blocked: whyNotManage() || (!isSet && 'Choose a password first'), 'aria-label': `Choose the rooms of ${thisMachine()}` }),
      button('Find my other machines', () => ownSheet('find'), { id: 'own-find', blocked: whyNotManage() })),
    note('To add a machine, install murmur there and run `murmur setup`. It asks for your password.'),
  ];
}

const OWN_TEXTS = {
  find: ['Your other machines were not found', null],
  join: ['This machine is not one of your machines yet', 'This machine is one of your machines now'],
  rooms: ['Your rooms are not known', null],
  enter: ['This machine did not come into the rooms', 'The rooms of this machine are chosen'],
  remove: ['The machine was not removed', 'The machine left all your machines and rooms'],
  forgot: ['The password is unchanged', 'The new password counts in 24 hours. Leave murmur running until then'],
  stop: ['The new password still waits', 'No new password waits any more. The one of now stays'],
  in: ['The password was not taken', 'This machine has the new password now'],
};
CARD_TEXTS.own = [({ own }) => OWN_TEXTS[own][0], ({ own }) => OWN_TEXTS[own][1]];
