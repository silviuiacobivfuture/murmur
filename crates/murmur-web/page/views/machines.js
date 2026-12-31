// The machines of the room: whether each is there, its version, what other agents
// may do on it, and which of its agents run. What belongs to one agent is on the
// page of that agent.

function machinesView() {
  const all = machines();
  const away = all.filter(({ online }) => !online).length;
  return [
    header('Machines', `${plural(all.length, 'machine', 'machines')}${away ? `, ${away} offline` : ''}`),
    column('machines', WIDEST, all.map(machinePart), all.length === 1 && note(ALONE),
      section('versions', 'New versions', null, updateAll(), lookSettings())),
  ];
}

// What the settings of a machine say, to draw them only if that changed.
function machinePart(machine) {
  const id = hex(machine.id);
  const busy = [...pending.values()].filter(({ kind }) => ['restart', 'policy', 'dismiss', 'update'].includes(kind)).length;
  const sign = [isPhone(), namesNow(), JSON.stringify([machine.online, machine.facts, machine.agents.map(({ name, title, status, policy }) => [name, title, status, policy])]), JSON.stringify(outbox),
    blocked(), busy, guest(), JSON.stringify(state.status.lead), state.menu && state.menu.id].join('|');
  return part('section', id, sign, () => machineSettings(machine));
}

function machineSettings(machine) {
  const id = hex(machine.id);
  const away = machine.is_foreign ? 'Offline' : 'Offline. Changes apply when it is back';
  const place = machine.is_this ? 'Serves this page' : (machine.online ? null : away);
  const current = machinePolicy(machine);
  const label = current === undefined ? 'Choose' : (current ? look('policy', current).word : 'Default (Ask)');
  return h('section', { key: id, class: 'section', 'data-machine': machine.name, 'data-item': '', tabindex: -1, 'aria-label': machine.name },
    h('div', { class: 'line machine-line' }, icon(machine.is_this ? 'DESKTOP' : 'LAPTOP', 20),
      grow(heading(machine.name), humanBadge(machine), place && (machine.online ? faint(place) : badge('WIFI_SLASH', place, 'plain')), !isPhone() && versionOf(machine)),
      !machine.is_foreign && !isPhone() && updateButton(machine),
      machineMenu(machine)),
    isPhone() && [versionOf(machine), !machine.is_foreign && line(updateButton(machine))],
    machine.is_this && rooms().length > 0 && note(inRooms()),
    machine.is_foreign ? theirAgents(machine) : [h('div', { key: 'policy', class: 'line' }, h('div', { class: 'lines grow' }, word('Receive policy', 'medium'), h('span', { class: 'small soft' }, policyReach(machine))),
      policyWaiting(machine, null), policyButton(machine, null, current, label)),
    machine.agents.map((agent) => agentSettings(machine, agent))]);
}

// What is seldom done with a machine. The owner of a room can send any away.
function machineMenu(machine) {
  const entries = [
    !machine.is_foreign && { name: 'Rename', about: 'Its agents and messages stay.', icon: 'PENCIL_SIMPLE', blocked: blocked(), run: () => openOverlay(rename(machine)) },
    !machine.is_foreign && {
      name: 'Allow other machines here', about: 'They and your phone can then work on it.', icon: 'LOCK_OPEN', run: () => permitSheet(machine.name), blocked: blocked(),
    },
    !(machine.is_foreign && guest()) && {
      name: 'Remove from the room', about: 'It can join again with your murmur password.', icon: 'TRASH', run: () => openOverlay(removeMachine(machine)),
      blocked: machine.is_this ? 'Remove this machine from another one, or leave the room on its page' : blocked(),
    },
  ].filter(Boolean);
  return entries.length > 0 && actionMenu(`machine-menu-${hex(machine.id)}`, `More for ${machine.name}`, entries);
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

// One agent: the way to its page, where everything is done to it.
function agentSettings(machine, agent) {
  const to = `${agent.name}@${machine.name}`;
  const leaving = isLeaving(hex(machine.id), agent.name);
  const seen = agentLook(machine, agent);
  return row({ key: agent.name, height: null, bleed: true, leads: true, class: 'row bleed member', name: `Open ${titleOfAgent(agent)}, ${to}, ${seen.word}` }, () => openAbout(to), icon(seen.icon, 20, seen.tone),
      h('span', { class: 'lines grow' }, word(titleOfAgent(agent), 'medium'), word([titleOfAgent(agent) !== agent.name && agent.name, seen.word].filter(Boolean).join(' · '), 'small soft')),
      isLead(to) && leadBadge(), leaving && badge('CLOCK', 'Removal waiting', 'warn'));
}

const dismissAgent = (machine, agent) => askFirst(`Remove ${agent}@${machine.name} from the room?`,
  'It stops receiving messages and has no role or project here any more. The Claude session keeps running and can join again. Its messages stay in the history.',
  'Remove agent', {
    kind: 'dismiss', path: 'dismiss', body: { agent: { agent, machine: machine.name } },
    change: { change: 'dismiss', machine: hex(machine.id), agent },
  });

const removeMachine = (machine) => askWithPassword(`Remove ${machine.name} from the room?`,
  'This cannot be undone. The machine can join again with your murmur password. It keeps what it already received, but gets nothing new.',
  'Remove machine', { kind: 'remove', machine: machine.name, path: 'remove', body: { machine: machine.name } });

// One button for the whole room.
const updateAll = () => h('div', { key: 'update all', class: 'line wraps' },
  button(machines().some((machine) => machine.is_foreign) ? 'Update all of your machines' : 'Update every machine', () => askUpdate([]), {
    icon: 'DOWNLOAD_SIMPLE',
    blocked: blocked() || (machines().filter((machine) => !machine.is_foreign).every(isUpdating) ? 'All machines are updating now' : null),
  }), faint('Installs the newest signed release. Agents keep running.'));

// Whether this machine looks for new versions by itself.
const lookSettings = () => block({ key: 'look' },
  h('div', { class: 'line wraps' }, word('Look for new versions', 'medium'), segmented('Look for new versions', [[true, 'CHECK', 'On'], [false, 'PROHIBIT', 'Off']], !state.status.update_check_off, (enabled) => {
    if (enabled === Boolean(state.status.update_check_off) && isOnline()) act({ kind: 'update-look', path: 'asks/updates', enabled, body: { ask: 'look', enabled } });
  }), h('span', { class: 'grow' }), button('Look now', () => act({ kind: 'update-check', path: 'asks/updates', body: { ask: 'check' } }), { icon: 'ARROWS_CLOCKWISE', blocked: blocked() })),
  note(`Once a day, ${thisMachine()} asks GitHub which version is the newest. That says nothing about you. Nothing is installed before you say so.`));

// Shown for agents that were started with `murmur claude`.
function restartAgent(machine, agent) {
  const to = `${agent}@${machine.name}`;
  return askFirst(`Restart ${to}?`,
    'Its Claude ends and starts again with the same options, and continues the conversation. What it is doing right now is interrupted.',
    'Restart agent', { kind: 'restart', path: 'restart', agent: to, body: { agent: { agent, machine: machine.name } } });
}

// Gives the page what it needs of these screens.
machinesScript.made = { machinesView, permitSheet, restartAgent, dismissAgent };
