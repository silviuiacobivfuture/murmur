// Machines and agents, the web page and phones, the PIN, storage and
// appearance.

// What it is about, and beside or below it what can be set.
const settingsPart = (title, about, ...cards) => h('section', { key: title, class: 'group wide', 'data-item': '', tabindex: -1, 'aria-label': title },
  h('div', { class: 'lines' }, heading(title), about && note(about)), h('div', { class: 'cards' }, ...cards));

function settingsView() {
  const { status } = state;
  return [
    header('Settings', ''),
    column('settings', null,
      settingsPart('Machines and agents', 'Changes work from any machine in the room.', updateAll(), machines().map(machinePart)),
      settingsPart('Humans', 'Everybody who takes part in this room.', humanSettings(status)),
      settingsPart('Rooms', `${thisMachine()} can be in several. Each agent is in one of them.`, placeSettings()),
      settingsPart('Trusted nets', 'The networks this room may live on. It belongs to one at a time.', netSettings()),
      settingsPart('Web page', 'Check on your agents from a phone in the same tailnet.', mobileSettings(status)),
      settingsPart('Tasks and Plane', 'What your agents work on, in a list that you see too.', planeSettings()),
      settingsPart('Main machine and leads', 'What only one machine can do at a time.', mainSettings()),
      settingsPart('PIN', 'Stops agents with shell access from acting as you.', pinSettings(status.pin_set)),
      settingsPart('Notifications', `How ${thisMachine()} tells you that an agent needs you.`, popupSettings(status.popups)),
      settingsPart('New versions', 'murmur tells you when there is one.', lookSettings()),
      settingsPart('Storage', `How much ${thisMachine()} keeps.`, storageSettings()),
      settingsPart('Experimental', 'May change or go away.', sendingSettings(status.fast_sending)),
      settingsPart('This page', 'Kept in this browser.', pageSettings()),
      faint(`murmur ${oneLine(status.version, 40)}`)),
  ];
}

const thisMachine = () => (machines().find((machine) => machine.is_this) || { name: 'the computer' }).name;

// What the settings of a machine say, to draw them only if that changed.
function machinePart(machine) {
  const id = hex(machine.id);
  const busy = [...pending.values()].filter(({ kind }) => ['restart', 'policy', 'dismiss', 'update'].includes(kind)).length;
  const sign = [namesNow(), JSON.stringify([machine.online, machine.facts, machine.agents.map(({ name, policy }) => [name, policy])]), JSON.stringify(outbox),
    blocked(), busy, guest(), JSON.stringify(state.status.lead), state.menu && state.menu.id].join('|');
  return part('section', id, sign, () => machineSettings(machine));
}

function machineSettings(machine) {
  const id = hex(machine.id);
  const away = machine.is_foreign ? 'Offline' : 'Offline. Changes apply when it is back';
  const place = machine.is_this ? 'Serves this page' : (machine.online ? 'Online' : away);
  const current = machinePolicy(machine);
  const label = current === undefined ? 'Choose' : (current ? look('policy', current).word : 'Default (Ask)');
  return card({ key: id, 'aria-label': machine.name },
    h('div', { class: 'line wraps machine-line' }, icon(machine.is_this ? 'DESKTOP' : 'LAPTOP', 20),
      grow(heading(machine.name), humanBadge(machine), faint(place), versionOf(machine)),
      !machine.is_foreign && [updateButton(machine),
        button('Rename', () => openOverlay(rename(machine)), { icon: 'PENCIL_SIMPLE', blocked: blocked() })],
      // The owner of a room can send any machine away.
      !(machine.is_foreign && guest()) && button('Remove', () => openOverlay(removeMachine(machine)), {
        icon: 'TRASH',
        blocked: machine.is_this ? 'Remove this machine from another one, or leave the room in a terminal' : blocked(),
      })),
    divider(),
    machine.is_foreign ? theirAgents(machine) : [h('div', { key: 'policy', class: 'line wraps' }, grow(word('Receive policy', 'medium'), faint(policyReach(machine))),
      policyWaiting(machine, null), policyButton(machine, null, current, label)),
    machine.agents.map((agent) => agentSettings(machine, agent))]);
}

// The agents of another Human, to look at only.
const theirAgents = (machine) => [
  note(`Only ${otherOf(machine)} decides about policies, restarts and updates here.`),
  machine.agents.map((agent) => {
    const to = `${agent.name}@${machine.name}`;
    return h('div', { key: agent.name, class: 'line theirs' }, word(titleOfAgent(agent), 'medium'),
      isLead(to) && leadBadge(), word(to, 'small soft'));
  }),
];

function agentSettings(machine, agent) {
  const to = `${agent.name}@${machine.name}`;
  const { policy, source: from } = agent.policy;
  const own = from === 'agent';
  const { word: name } = look('policy', policy);
  const leaving = isLeaving(hex(machine.id), agent.name);
  return [
    h('div', { key: `line ${agent.name}`, class: 'divider' }),
    h('div', { key: agent.name, class: 'line member wraps' },
      grow(word(titleOfAgent(agent), 'medium'), word(to, 'small soft')),
      isLead(to) ? leadBadge() : !leaving && !guest() && leadButton(machine, agent.name),
      leaving && badge('CLOCK', 'Removal waiting', 'warn'),
      policyWaiting(machine, agent.name),
      policyButton(machine, agent.name, own ? policy : null, own ? name : `Inherited (${name})`),
      restartButton(machine, agent.name),
      iconButton('TRASH', `Remove ${to} from the room`, () => openOverlay(dismissAgent(machine, agent.name)), {
        blocked: blocked() || (leaving ? 'It is removed when its machine is back' : null),
      })),
  ];
}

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

const dismissAgent = (machine, agent) => askFirst(`Remove ${agent}@${machine.name} from the room?`,
  'It stops receiving messages and leaves its teams. The Claude session keeps running and can join again. Its messages stay in the history.',
  'Remove agent', {
    kind: 'dismiss', path: 'dismiss', body: { agent: { agent, machine: machine.name } },
    change: { change: 'dismiss', machine: hex(machine.id), agent },
  });

const removeMachine = (machine) => askFirst(`Remove ${machine.name} from the room?`,
  'This cannot be undone. The machine must join again with the password. It keeps what it already received, but gets nothing new.',
  'Remove machine', { kind: 'remove', machine: machine.name, path: 'remove', body: { machine: machine.name } });

function pinSettings(set) {
  const edit = (purpose) => () => openOverlay(pinPrompt(purpose));
  let mark = badge('LOCK_OPEN', 'Not set', 'plain');
  if (set) mark = isLocked() ? badge('LOCK', 'Set, locked', 'good') : badge('LOCK_OPEN', 'Set, unlocked', 'accent');
  return card({ key: 'pin' },
    line(grow(mark), set
      ? [button('Change', edit('change'), { blocked: blocked() }),
        button('Remove', edit('remove'), { icon: 'TRASH', blocked: blocked() })]
      : button('Set a PIN', edit('set'), { icon: 'LOCK', blocked: blocked() || (guest() && 'In a room of somebody else, run `murmur pin set` on the computer') })),
    !set && note('Recommended only if your agents run commands without asking you: they could then use murmur to allow their own messages or write as you.'),
    note(!isHome() ? 'With a PIN, this page asks for it once before you write messages or change anything in this room. It locks again 10 minutes after the last use.' : 'With a PIN, this page asks for it once before you remove machines, pair or remove devices, move the main machine or a home, start a Claude, let one run a command, turn the page off or change storage limits. It locks again 10 minutes after the last use. Paired devices write messages, answer approvals and change policies without it.'));
}

// As in murmur-core.
const POPUPS = {
  simple: 'A notification closes by itself, and a click opens murmur. You see the reason there before you decide.',
  buttons: 'Notifications have Allow and Deny. Quicker, but easier to press by mistake, and with dunst they open a menu that takes the keyboard.',
  off: 'No notifications. Agents wait until you open murmur or look at its status bar.',
};

function popupSettings(current) {
  const options = [['simple', 'BELL_RINGING', 'Simple'], ['buttons', 'SHIELD_CHECK', 'With buttons'], ['off', 'PROHIBIT', 'Off']];
  return card({ key: 'popups' },
    h('div', { class: 'line wraps' }, word('Show them', 'medium'), segmented('Notifications', options, current, (popups) => {
      if (popups !== current && isOnline()) act({ kind: 'popups', path: 'popups', body: { popups } });
    })),
    note(POPUPS[current]));
}

function sendingSettings(current) {
  const options = [[false, 'PROHIBIT', 'Standard'], [true, 'ARROW_UP', 'Faster']];
  return card({ key: 'sending' },
    h('div', { class: 'line wraps' }, word('Faster sending on poor connections', 'medium'), segmented('Way of sending', options, current, (fast) => {
      if (fast !== current && isOnline()) act({ kind: 'sending', path: 'sending', body: { fast } });
    })),
    // As in murmur-proto.
    note(`Files leave ${thisMachine()} much faster over Wi-Fi or mobile networks that lose packets. It can slow down other traffic on the same connection, and the method is not proven yet. Connections open again when you change it.`));
}

function pageSettings() {
  const options = [['dark', 'MOON', 'Dark'], ['light', 'SUN', 'Light'], ['system', 'CIRCLE_HALF', 'System']];
  return card({ key: 'page' },
    h('div', { class: 'line wraps' }, word('Theme', 'medium'), segmented('Theme', options, prefs.theme, (theme) => {
      prefs.theme = theme;
      savePrefs();
      applyTheme();
      draw();
    })),
    layoutChoice(),
    h('div', { key: 'letters', class: 'line wraps' }, word('Keys of one letter', 'medium'), segmented('Keys of one letter', [[true, 'KEYBOARD', 'On'], [false, 'PROHIBIT', 'Off']], prefs.letters, (letters) => {
      prefs.letters = letters;
      savePrefs();
      draw();
    }), faint('Off if you speak to this device instead of typing')),
    divider(),
    h('div', { class: 'line tall-line' }, word('Save files to', 'medium'), word("Your browser's download folder", 'soft')));
}
