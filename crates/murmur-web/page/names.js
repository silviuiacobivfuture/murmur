// Agents are renamed when their Claude session gets a new title, and machines
// can be renamed too. This keeps track of it, so a conversation stays the same
// one under its new name.

const names = {
  // Every machine seen so far, by its ID, with its current name.
  machines: new Map(),
  // From a former agent name to the one that replaced it, by machine.
  agents: new Map(),
};

const agentKey = (machine, agent) => `${machine} ${agent}`;

// Compares two states and returns a function that gives the new address for an
// old one, or null if nothing was renamed.
//
// Machines are recognised by their key. The computer does not say which agent
// was renamed, so an agent counts as renamed only if exactly one disappeared
// and one appeared in the same folder. If it is unclear, nothing moves.
function followNames(before, after) {
  const agents = new Map();
  const machines = new Map();
  for (const machine of after.machines) {
    const id = hex(machine.id);
    names.machines.set(id, machine.name);
    const old = before && before.machines.find((other) => hex(other.id) === id);
    if (old) {
      if (old.name !== machine.name) machines.set(old.name, machine.name);
      for (const [from, to] of renamedAgents(old, machine)) {
        agents.set(`${from}@${old.name}`, `${to}@${machine.name}`);
        names.agents.set(agentKey(id, from), to);
      }
    }
    // A name in use again belongs to whoever has it now.
    for (const agent of machine.agents) names.agents.delete(agentKey(id, agent.name));
  }
  if (!agents.size && !machines.size) return null;
  return (recipient) => {
    if (isGroup(recipient)) return recipient;
    if (agents.has(recipient)) return agents.get(recipient);
    const { agent, machine } = address(recipient);
    return `${agent}@${machines.get(machine) || machine}`;
  };
}

function renamedAgents(before, after) {
  const missing = (list, others) => list.filter((a) => !others.some((b) => b.name === a.name));
  const gone = missing(before.agents, after.agents);
  const fresh = missing(after.agents, before.agents);
  const inFolder = (list, folder) => list.filter((agent) => agent.folder === folder);
  return gone
    .filter(({ folder }) => inFolder(gone, folder).length === 1 && inFolder(fresh, folder).length === 1)
    .map((old) => [old.name, inFolder(fresh, old.folder)[0].name]);
}

// The current address for one that was recorded earlier.
function currentAddress(id, recorded) {
  let { agent } = recorded;
  // A chain is at most as long as the map, even if it were a circle.
  for (let step = 0; step < names.agents.size; step += 1) {
    const next = names.agents.get(agentKey(id, agent));
    if (!next) break;
    agent = next;
  }
  return `${agent}@${names.machines.get(id) || recorded.machine}`;
}

// Changes whenever somebody may be called something else.
let named = { status: null, sign: '' };
function namesNow() {
  const { status } = state;
  if (named.status !== status) {
    const people = !status ? [] : status.machines.map((machine) => [machine.name, machine.is_foreign && machine.human, machine.agents.map(({ name, title }) => `${name} ${title}`)]);
    named = { status, sign: `${here.id} ${JSON.stringify(people)}` };
  }
  return named.sign;
}

const receiverOf = (message) => currentAddress(hex(message.machine), message.to);

// The agent that wrote a message, or null for the Human. The machine comes from
// the log entry, which is signed.
const authorOf = (item, message) => (message.from === 'user' ? null
  : currentAddress(hex(item.id.author), { agent: message.from.agent, machine: item.machine }));
