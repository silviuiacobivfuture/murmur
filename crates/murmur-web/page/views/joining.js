// What to say when there is no agent to write to: how one joins.

// Why a search did not lead to an agent: { on } if only machines have this
// name, { agents } if the session has none, { name } otherwise. `matched` is
// what the search found.
function whatIsMissing(query, matched) {
  // People write a machine's name like a team's.
  const name = query.trim().toLowerCase().replace(/^@+/, '');
  if (name && matched.every(isTeam)) {
    const names = machines().filter((machine) => !machine.agents.length && machine.name.includes(name))
      .map((machine) => `${machine.name}${ofHuman(otherOf(machine))}`);
    if (names.length) return { on: names.join(' or ') };
  }
  if (!allAgents().length) return { agents: true };
  return matched.length ? null : { name: true };
}

// What to type in Claude Code to join the session that is shown. The first
// session would get the agent if no other was named.
const joinCommand = () => (sessions().length > 1 && state.status.session ? `/murmur in ${state.status.session}` : '/murmur');

function explainMissing({ on, name }) {
  if (name) return note('No agent or team has this name.');
  return h('div', { key: 'joining', class: 'joining' },
    h('p', { class: 'medium' }, on ? `No agent has joined on ${on}` : 'No agent has joined yet'),
    note(on ? `On ${on}:` : 'On the machine where it should work:'),
    joiningStep('1. Open a terminal and run `claude`.', 'claude'),
    joiningStep(`2. Type ${joinCommand()} in it.`, joinCommand()),
    note('It then appears here.'),
    joiningStep('If Claude does not know /murmur, run `murmur plugin install` on that machine first, then start claude again.', 'murmur plugin install'));
}

// An instruction with a button that copies its command.
const joiningStep = (text, command) => h('div', { key: command, class: 'line' }, grow(note(text)),
  iconButton('COPY', `Copy ${command}`, () => copyText(command, `Copied ${command}`)));

const theyJoin = (human) => `${human} types ${joinCommand()} in each Claude session that should take part.`;

// The same in short, for a machine that is named already.
function joiningHint(machine) {
  if (machine.is_foreign) return `No agent of ${otherOf(machine)} has joined here yet. ${theyJoin(otherOf(machine))}`;
  return `No agent has joined yet. Open a terminal on ${machine.is_this ? 'this' : 'that'} machine, run \`claude\`, then type ${joinCommand()} in it.`;
}
