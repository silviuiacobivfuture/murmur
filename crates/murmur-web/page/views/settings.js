// How this page, this computer and new rooms work. What belongs to one room is on
// its page, see `room/room.js`, and what belongs to a machine in `machines.js`.

function settingsView() {
  const { status } = state;
  const own = thisMachine();
  // Its parts come from some files. It is shown once all are there, so that no part moves.
  const late = [lazy, ownScript, soundScript, sheets];
  for (const script of late) if (!script.made && !script.loading && !script.failure) loadScript(script);
  if (late.some((script) => script.loading && !script.made)) return [header('Settings', ''), waitFor('Opening')];
  return [
    header('Settings', ''),
    sections('settings', 'the settings', [
      ['guide', 'CHECKS', GUIDE, () => lateView(lazy, 'guideSettings'), undefined, 'What is done, and what is left until your room works.'],
      ['password', 'LOCK', 'Password and machines', () => lateView(ownScript, 'settings'), undefined, 'One password for all your rooms and machines. A room can have a PIN besides.'],
      ['page', 'SUN', 'This page', pageSettings, undefined, 'For this browser only.'],
      ['popups', 'BELL_RINGING', 'Notifications', () => [lateView(lazy, 'popupSettings', status.popups), lateView(soundScript, 'soundSettings')], undefined, 'How murmur tells you that an agent needs you.'],
      ['web', 'DEVICE_MOBILE', 'Web page', () => lateView(sheets, 'mobileSettings', status), undefined, `For ${own}. Check on your agents from a phone in the same tailnet.`],
      ['texts', 'FILE', 'Text for all agents', () => setting('How your agents work', 'All of your agents read it, in all of your rooms.', button('Open the text', () => openText('global'))), undefined, 'What each of your agents has to know.'],
      ['plane', 'CHECK_SQUARE', 'Tasks and Plane', planeSettings, undefined, 'For all of your rooms: what your agents work on, in a list that you see too.'],
      ['router', 'TREE_STRUCTURE', 'Messages without an address', () => lateView(lazy, 'routeSettings'), undefined, `For ${own}: murmur finds the room and agent for your words.`],
      ['defaults', 'STACK', 'Defaults for new rooms', defaultsSettings, undefined, 'Changing them changes no room that is there.'],
      ['rare', 'GEAR', 'Rarely needed', () => [lateView(lazy, 'sendingSettings', status.fast_sending), letterSettings()], 'Faster sending, keys of one letter'],
      ['version', 'DOWNLOAD_SIMPLE', 'Version', () => [setting('Start murmur at login', 'You set it on the page of this machine, with the rest of its settings.', button('Open', () => openMachine(own), { id: 'at-login', 'aria-label': 'Open: Start murmur at login' })), line(word(`murmur ${oneLine(status.version, 40)} on ${own}`), h('span', { class: 'grow' }), button('Machines', () => openView('Machines')))], undefined],
    ]),
  ];
}

const thisMachine = () => (machines().find((machine) => machine.is_this) || { name: 'the computer' }).name;

// The first choice returns to what is inherited.
const inherited = (agent) => (agent
  ? ['Inherit', 'Uses the policy of its machine.']
  : ['Default', 'Uses Ask, the built-in policy.']);

function policyWaiting(machine, agent) {
  const waiting = waitingPolicy(hex(machine.id), agent);
  if (!waiting) return null;
  const name = waiting.policy ? look('policy', waiting.policy).word : inherited(agent)[0];
  return badge('CLOCK', `${name} waiting`, 'warn', `It takes effect when ${machine.name} is reachable again`);
}

function policyButton(machine, agent, current, label) {
  const whose = agent ? `${agent}@${machine.name}` : machine.name;
  const options = [[null, ...inherited(agent)],
    ...['ask', 'auto', 'inbox', 'block'].map((policy) => {
      const { word: name, about } = look('policy', policy);
      return [policy, name, about];
    })];
  const choose = (policy) => {
    if (policy === current) return;
    act({
      kind: 'policy', path: 'policy',
      body: { scope: agent ? { agent: { agent, machine: machine.name } } : { machine: machine.name }, policy },
      change: { change: 'policy', machine: hex(machine.id), agent, policy, whose },
    });
  };
  return menuButton(`policy-${hex(machine.id)}-${agent || ''}`, `Receive policy for ${whose}: ${label}`, label, options, current, choose);
}

function pageSettings() {
  const options = [['dark', 'MOON', 'Dark'], ['light', 'SUN', 'Light'], ['system', 'CIRCLE_HALF', 'System']];
  return block({ key: 'page' },
    h('div', { class: 'line wraps' }, word('Theme', 'medium'), segmented('Theme', options, prefs.theme, (theme) => {
      prefs.theme = theme;
      savePrefs();
      applyTheme();
      draw();
    })),
    layoutChoice(),
    h('div', { class: 'line tall-line' }, word('Save files to', 'medium'), word("Your browser's download folder", 'soft')));
}

const letterSettings = () => block({ key: 'letters' }, h('div', { class: 'line wraps' }, word('Keys of one letter', 'medium'),
  segmented('Keys of one letter', [[true, 'KEYBOARD', 'On'], [false, 'PROHIBIT', 'Off']], prefs.letters, (letters) => {
    prefs.letters = letters;
    savePrefs();
    draw();
  })), note('For this browser only. Turn them off if you speak to this device instead of typing.'));
