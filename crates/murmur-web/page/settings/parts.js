// Short parts of the settings that are on no other screen.

const LOG_AGENTS = 'Your agents can then tell you why something in murmur did not work. They see names of files, agents and machines, and never the text of messages, what you copied, or a password. Each reading is in the log. It counts on all your machines, and agents of other people can never read it.';

function sendingSettings(current) {
  const options = [[false, 'PROHIBIT', 'Standard'], [true, 'ARROW_UP', 'Faster']];
  return block({ key: 'sending' },
    h('div', { class: 'line wraps' }, word('Faster sending on poor connections', 'medium'), segmented('Way of sending', options, current, (fast) => {
      if (fast !== current && isOnline()) act({ kind: 'sending', path: 'sending', body: { fast } });
    }, blocked())),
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
    }, blocked())),
    note(POPUPS[current]));
}

const letterSettings = () => block({ key: 'letters' }, h('div', { class: 'line wraps' }, word('Keys of one letter', 'medium'),
  segmented('Keys of one letter', [[true, 'KEYBOARD', 'On'], [false, 'PROHIBIT', 'Off']], prefs.letters, (letters) => {
    prefs.letters = letters;
    savePrefs();
    draw();
  })), note('For this browser only. Turn them off if you speak to this device instead of typing.'));

function logSettings(current) {
  return block({ key: 'logs' }, h('div', { class: 'line wraps' }, word('Agents may read the log', 'medium'),
    segmented('Agents may read the log', [[true, 'CHECK', 'On'], [false, 'PROHIBIT', 'Off']], current, (allowed) => {
      if (allowed !== current && isOnline()) act({ kind: 'log-agents', path: 'asks/log', allowed, body: { ask: 'set_agents', allowed } });
    }, blocked())),
    // As in murmur-proto.
    note(LOG_AGENTS));
}

function startSettings() {
  const now = state.status.start_windows || USUAL_WINDOWS;
  return block({ key: 'starts' },
    h('label', { class: 'line permission' }, h('input', { type: 'checkbox', id: 'start-windows', checked: now.all, disabled: Boolean(blocked()), onchange: ({ target }) => {
      const shown = target.checked;
      act({ kind: 'start-windows', path: 'asks/defaults', shown, body: { ask: 'windows', shown, everywhere: true } });
    } }), h('span', null, START_WINDOWS)),
    (now.own ?? null) !== null && note(`${thisMachine()} has a choice of its own. You change it on its page.`),
    note(aboutWindows(now, thisMachine())));
}

// Plane, and the checks of the projects of this room.
const planeSettings = () => {
  const now = plane();
  const place = now && `${now.address}/${now.workspace}`;
  return block({ key: 'plane' }, h('div', { class: 'line wraps' }, grow(now
    ? badge(...(now.problem ? ['WARNING_CIRCLE', 'Connected, with a problem', 'bad'] : ['CHECK_CIRCLE', 'Connected', 'good'])) : badge('CIRCLE_DASHED', 'Off', 'plain'), now && faint(place)),
  now && button('Tasks', () => openView('Tasks'), { icon: 'CHECK_SQUARE' }), button(now ? 'Plane' : 'Connect Plane', () => openView('Plane'))),
  now && taskProjects().map((project) => setting(`Checks of ${oneLine(project.name, 40)}`, `${project.key} in this room: ${levelName(project)}`, button('Change', () => showProject(project.key, 'checks'), { 'aria-label': `Change the checks of ${project.key}` }))),
  note(now ? 'Whether agents get tasks is set for each room, and the project for each agent.' : 'Off until you connect it. The tasks are kept in Plane, a program for projects that you or your company runs. murmur shows you each step.'));
};
