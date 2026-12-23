// Changes that a machine has not applied yet. The daemon accepts a change for
// an offline machine and applies it when that machine returns, but the status
// does not list such changes, so the page remembers those made here.

// How long an online machine may take before its reported state is believed.
const PATIENCE = 30000;
const pending = new Map();

const machineBy = (id) => state.status.machines.find((machine) => hex(machine.id) === id);
const agentBy = (id, name) => (machineBy(id)?.agents || []).find((agent) => agent.name === name);

// `met` tells from the status whether the change has been applied.
function expect(key, machine, value, met) {
  pending.set(key, { machine, value, met, since: Date.now() });
}

function settle() {
  for (const [key, change] of pending) {
    const machine = machineBy(change.machine);
    // Waiting for an unreachable machine has no time limit.
    if (machine && !machine.online) change.since = Date.now();
    if (!machine || change.met() || Date.now() - change.since > PATIENCE) pending.delete(key);
  }
}

// Says when a change will be applied, if it is not at once.
const whenBack = (id) => {
  const machine = machineBy(id);
  return machine && !machine.online ? ` ${machine.name} is unreachable and applies it when it is back.` : '';
};
