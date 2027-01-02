// The machines of the room at a glance: whether each is there, how busy it is and what
// needs a look. Each opens its page, where all that can be done with it is.

function machinesView() {
  const all = machines();
  const away = all.filter(({ online }) => !online).length;
  const own = inOrder(all.filter(isMine));
  const others = all.filter((machine) => !isMine(machine));
  const reason = own.some((machine) => machine.online) && listNote();
  return [
    header('Machines', `${plural(all.length, 'machine', 'machines')}${away ? `, ${away} offline` : ''}`),
    column('machines', WIDEST, reason, offerPart(), h('div', { key: 'own', class: 'rows' }, own.map(machineRow)), all.length === 1 && note(ALONE),
      others.length > 0 && section('others', 'Of others', null, h('div', { class: 'rows' }, others.map(machineRow))),
      section('versions', 'New versions', null, updateAll(), lookSettings())),
  ];
}

// The load needs the PIN. Said once, and not in each row.
function listNote() {
  if (!state.status.pin_set) return h('div', { key: 'why', class: 'line wraps' }, h('p', { class: 'note grow' }, 'This page shows how busy your machines are only in a room with a PIN.'), !guest() && button('Set a PIN', () => openOverlay(pinPrompt('set')), { icon: 'LOCK', blocked: blocked() }));
  return isLocked() && h('div', { key: 'why', class: 'line wraps' }, h('p', { class: 'note grow' }, 'Unlock to see how busy your machines are.'), button('Unlock', () => openOverlay(pinPrompt('unlock')), { icon: 'LOCK_OPEN', blocked: blocked() }));
}

// What is wrong with a machine now, in short, or null.
function troubleOf(machine) {
  const update = updateOf(machine);
  const { warnings } = gaugesOf(hex(machine.id));
  const [first, ...more] = (machine.online && warnings) || [];
  if (first) return `${troubleWords(first)}${more.length ? ` and ${more.length} more` : ''}`;
  return update && update.failed ? 'The update failed' : null;
}

const troubleWords = ({ kind, about }) => (
  { disk_full: 'Disk almost full', too_hot: about ? `${oneLine(about, 30)} too hot` : 'Too hot', memory_short: 'Little memory left' }[kind] || 'Needs a look');

// What needs a look comes first, then the main machine, and the others by name. The order
// stays while the list is open: a row that moves under a finger opens the wrong machine.
function inOrder(list) {
  if (gauges.order && list.every((machine) => gauges.order.includes(hex(machine.id)))) return [...list].sort((a, b) => gauges.order.indexOf(hex(a.id)) - gauges.order.indexOf(hex(b.id)));
  const { main } = rolesNow();
  const rank = (machine) => (troubleOf(machine) ? 0 : main && main.machine === machine.name ? 1 : machine.online ? 2 : 3);
  const sorted = [...list].sort((a, b) => rank(a) - rank(b) || (a.name < b.name ? -1 : 1));
  gauges.order = sorted.map((machine) => hex(machine.id));
  return sorted;
}

const LISTED_METRICS = ['cpu', 'memory', 'full'];

function machineRow(machine) {
  const known = gaugesOf(hex(machine.id));
  const trouble = troubleOf(machine);
  const isMain = rolesNow().main && rolesNow().main.machine === machine.name;
  const { name, agents } = machine;
  const about = [machine.online ? 'Online' : 'Offline', isMain && 'main machine', machine.is_this && 'serves this page', agents.length ? plural(agents.length, 'agent', 'agents') : 'no agents'].filter(Boolean).join(' · ');
  const isShown = isMine(machine) && machine.online && !isLocked() && state.status.pin_set;
  const isComing = isShown && !known.live && !known.failure;
  const values = isShown && (known.live || isComing) ? METRICS.filter(({ id }) => LISTED_METRICS.includes(id)).map((metric) => [{ cpu: 'CPU', memory: 'Memory', full: 'Disk' }[metric.id], isComing ? { text: '–' } : metric.now(known)]) : [];
  const old = isShown && !known.live && known.failure && (known.failure.code === 'machine.outdated' ? 'Needs a newer murmur' : `No values: ${known.failure.message}`);
  const says = [name, about, otherOf(machine) && `of ${otherOf(machine)}`, trouble, ...(isComing ? [] : values).map(([what, value]) => `${what} ${value.missing || value.text}`), old].filter(Boolean).join(', ');
  return row({ key: hex(machine.id), height: null, bleed: true, leads: true, class: 'row bleed machine-row', name: `Open ${says}`, 'data-item': '', 'data-machine': name }, () => openMachine(name),
    icon(machine.online ? (machine.is_this ? 'DESKTOP' : 'LAPTOP') : 'WIFI_SLASH', 20),
    h('span', { class: 'lines grow' },
      h('span', { class: 'line wraps' }, word(name, 'medium'), humanBadge(machine), trouble && badge('WARNING', trouble, 'warn')),
      h('span', { class: 'small soft two-lines' }, about), old && h('span', { class: 'small warn' }, old),
      values.length > 0 && h('span', { class: 'row-values' }, values.map(([what, value]) => h('span', { class: `row-value ${value.tone || ''}` },
        h('span', { class: 'line small' }, h('span', { class: 'soft grow' }, what), h('span', { class: 'medium' }, value.missing ? 'none' : value.text)),
        h('span', { class: 'meter' }, h('span', { css: { width: `${Math.min(100, (value.share || 0) / 10)}%` } })))))));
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
function agentSettings(machine, agent, load, isComing = false) {
  const to = `${agent.name}@${machine.name}`;
  const leaving = isLeaving(hex(machine.id), agent.name);
  const seen = agentLook(machine, agent);
  return row({ key: agent.name, height: null, bleed: true, leads: true, drop: to, class: `row bleed member ${load || isComing ? 'loads' : ''}`, name: `Open ${titleOfAgent(agent)}, ${to}, ${seen.word}` }, () => openAbout(to), icon(seen.icon, 20, seen.tone),
      h('span', { class: 'lines grow' }, word(titleOfAgent(agent), 'medium'), word([titleOfAgent(agent) !== agent.name && agent.name, seen.word, load && `${percent(load.cpu)} of the processor, ${size(load.memory)}, ${plural(load.processes, 'program', 'programs')}`].filter(Boolean).join(' · '), 'small soft'),
        (load || isComing) && h('span', { class: 'meter', 'aria-hidden': 'true' }, h('span', { css: { width: `${load ? (load.cpu / 10).toFixed(1) : 0}%` } }))),
      isLead(to) && leadBadge(), leaving && badge('CLOCK', 'Removal waiting', 'warn'));
}

const dismissAgent = (machine, agent) => askFirst(`Remove ${agent}@${machine.name} from the room?`,
  `${state.status.lead && at(state.status.lead) === `${agent}@${machine.name}` ? 'It is the lead. Choose the next lead in the room, under Overview. Without that, the room has no lead. ' : ''}It stops receiving messages and has no role or project here any more. The Claude session keeps running and can join again. Its messages stay in the history.`,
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
