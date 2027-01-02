// Removes an agent from the room. The lead stays, so its menu offers no such thing.

function leaves(who) {
  const agent = address(who);
  const machine = machines().find(({ name }) => name === agent.machine);
  return {
    kind: 'dismiss', path: 'dismiss', body: { agent },
    change: { change: 'dismiss', machine: machine ? hex(machine.id) : '', agent: agent.agent },
  };
}

const dismissAgent = (machine, agent) => {
  const who = `${agent}@${machine.name}`;
  return askFirst(`Remove ${who} from the room?`,
    'It stops receiving messages and has no role or project here any more. The Claude session keeps running and can join again. Its messages stay in the history.',
    'Remove agent', leaves(who));
};
