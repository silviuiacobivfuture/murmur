// Versions, updates and restarts of any machine and agent.

const isLead = (to) => Boolean(state.status && state.status.lead) && at(state.status.lead) === to;

const leadBadge = () => h('span', { class: 'crown' }, badge('CROWN', 'Lead', 'accent',
  'It leads the work of this room: it splits larger tasks and gathers the results. It cannot approve anything for you.'));

const factsOf = (machine) => (machine.online ? machine.facts : null);
const updateOf = (machine) => machine.facts && machine.facts.update;
const isUpdating = (machine) => updateOf(machine) === 'running';

const askUpdate = (list) => act({ kind: 'update', path: 'update', machine: list[0] || null, body: { machines: list } });

function updateButton(machine) {
  const old = machine.online && !machine.facts
    && 'Run `murmur update` on that machine once. Later versions update from here';
  return button('Update', () => askUpdate([machine.name]), {
    icon: 'DOWNLOAD_SIMPLE', 'aria-label': `Update ${machine.name}`,
    blocked: blocked() || old || (isUpdating(machine) ? 'It is updating now' : null),
  });
}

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

const subagentsOf = (machine, agent) => {
  const facts = factsOf(machine);
  return (facts && facts.subagents[agent]) || [];
};

// What a machine tells about agents that start there, and those that murmur started.
const startsOf = (machine) => (factsOf(machine) || {}).starts || { now: [], agents: [] };
const startAgent = () => withScript(agentScript, ({ openNewAgent }) => openNewAgent());

// What works for an agent right now, such as "2 Explore, 1 Plan".
const subagentSummary = (list) => countBy(list.map((one) => oneLine(one.kind, 40)))
  .map(([kind, count]) => `${count} ${kind}`).join(', ');

const ALONE = 'Only one machine is in the room. To add another, install murmur there and run `murmur setup`. It finds this machine and asks for your murmur password.';

const newMessage = (bareIcon = false) => button('New message', () => openOverlay(finder('write')), {
  icon: 'CHAT_TEXT', bareIcon, tip: bareIcon ? 'New message (Alt+N)' : 'Alt+N',
});

// Where an agent works and what it does there.
function placeOf(to, agent) {
  const { roles = [], project } = workOf(to) || {};
  const folder = oneLine(agent.folder, 200);
  return [folder && `Folder: ${folder}`, roles.length && `Roles: ${roles.join(', ')}`, project && `Project: ${project}`].filter(Boolean);
}
