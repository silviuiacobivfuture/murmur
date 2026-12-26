// Versions, updates and restarts of any machine and agent.

const isOrchestrator = (to) => Boolean(state.status && state.status.orchestrator) && at(state.status.orchestrator) === to;

const orchestratorBadge = () => h('span', { class: 'crown' }, badge('CROWN', 'Orchestrator', 'accent',
  'It leads the work of this session: it splits larger tasks and gathers the results. It cannot approve anything for you.'));

const factsOf = (machine) => (machine.online ? machine.facts : null);
const updateOf = (machine) => machine.facts && machine.facts.update;
const isUpdating = (machine) => updateOf(machine) === 'running';

const askUpdate = (list) => act({ kind: 'update', path: 'update', machine: list[0] || null, body: { machines: list } });

function updateButton(machine) {
  const old = machine.online && !machine.facts
    && 'Run `murmur update` on that machine once. Later versions update from here';
  return button('Update', () => askUpdate([machine.name]), {
    icon: 'DOWNLOAD_SIMPLE', small: true, 'aria-label': `Update ${machine.name}`,
    blocked: blocked() || old || (isUpdating(machine) ? 'It is updating now' : null),
  });
}

// One button for the whole session.
const updateAll = () => h('div', { key: 'update all', class: 'line wraps' },
  button(machines().some((machine) => machine.is_foreign) ? 'Update all of your machines' : 'Update every machine', () => askUpdate([]), {
    icon: 'DOWNLOAD_SIMPLE',
    blocked: blocked() || (machines().filter((machine) => !machine.is_foreign).every(isUpdating) ? 'All machines are updating now' : null),
  }), faint('Installs the newest signed release. Agents keep running.'));

// The version of a machine, and how its update went.
function versionOf(machine) {
  if (!machine.facts) return machine.online ? word('murmur 0.1.1 or older', 'small warn') : null;
  const version = `murmur ${oneLine(machine.facts.version, 40)}`;
  const update = updateOf(machine);
  if (update === 'running') return word(`${version}, updating`, 'small accent');
  if (update === 'current') return word(`${version}, the newest`, 'small good');
  if (update && update.failed) {
    const { message, why, fix } = update.failed;
    return word(`${version}. Update failed: ${oneLine(message, 120)}`, 'small bad', clean(`${message}\n${why}\n${fix}`));
  }
  return word(version, 'small soft');
}

// Shown for agents that were started with `murmur claude`.
function restartButton(machine, agent) {
  const facts = factsOf(machine);
  if (!facts || !facts.restartable.includes(agent)) return null;
  const to = `${agent}@${machine.name}`;
  return iconButton('ARROWS_CLOCKWISE', `Restart ${to}`, () => openOverlay(askFirst(`Restart ${to}?`,
    'Its Claude ends and starts again with the same options, and continues the conversation. What it is doing right now is interrupted.',
    'Restart agent', { kind: 'restart', path: 'restart', agent: to, body: { agent: { agent, machine: machine.name } } })),
  { blocked: blocked() });
}

const orchestratorButton = (machine, agent) => {
  const to = `${agent}@${machine.name}`;
  return iconButton('CROWN', `Make ${to} the orchestrator`, () => act({
    kind: 'orchestrator', path: 'orchestrator', agent: to, body: { agent: { agent, machine: machine.name } },
  }), { blocked: blocked() });
};

const subagentsOf = (machine, agent) => {
  const facts = factsOf(machine);
  return (facts && facts.subagents[agent]) || [];
};

// What works for an agent right now, such as "2 Explore, 1 Plan".
const subagentSummary = (list) => countBy(list.map((one) => oneLine(one.kind, 40)))
  .map(([kind, count]) => `${count} ${kind}`).join(', ');
