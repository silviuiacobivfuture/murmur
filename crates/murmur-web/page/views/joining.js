// What to show when there is no agent to write to: how one starts or joins.

// Why a search did not lead to an agent: { on } if only machines have this
// name, { agents } if the room has none, { name } otherwise. `matched` is
// what the search found.
function whatIsMissing(query, matched) {
  // People write a machine's name like a group's.
  const name = query.trim().toLowerCase().replace(/^@+/, '');
  if (name && matched.every(isGroup)) {
    const empty = machines().filter((machine) => !machine.agents.length && machine.name.includes(name));
    if (empty.length) return { on: empty.map((machine) => `${machine.name}${ofHuman(otherOf(machine))}`).join(' or '), first: empty[0].name };
  }
  if (!allAgents().length) return { agents: true };
  return matched.length ? null : { name: true };
}

// What to type in Claude Code to join the room that is shown. The first
// room would get the agent if no other was named.
const joinCommand = () => (rooms().length > 1 && state.status.room ? `/murmur in ${state.status.room}` : '/murmur');

function explainMissing({ on, first, name }) {
  if (name) return note('No agent or group has this name.');
  return h('div', { key: 'joining', class: 'joining' },
    h('p', { class: 'medium' }, on ? `No agent has joined on ${on}` : 'No agent has joined yet'),
    beginAgent(on && machines().find((machine) => machine.name === first)));
}

// Why no agent can start on a machine, and what to copy for it. As `StartLack` in murmur-proto.
function startLack(machine) {
  const { name, online, facts, is_foreign: isForeign, is_this: isThis } = machine;
  if (isForeign) return null;
  if (!online) return [`${name} is offline. Turn it on. murmur then sees it by itself.`];
  if (!facts) return isThis ? null : [`${name} needs a newer murmur. Type \`murmur update\` there.`, 'murmur update'];
  const { claude } = facts.tools || {};
  if (claude === 'missing') return [`${name} has no Claude Code. Install it there from this address.`, 'https://claude.com/claude-code'];
  return claude === 'no_plugin' ? [`Claude Code on ${name} does not know murmur. Type \`murmur plugin install\` there.`, 'murmur plugin install'] : null;
}

function lackLine(machine, [text, command]) {
  const other = !command && ownMachines().find((one) => !startLack(one));
  return h('div', { key: `lack ${machine.name}`, class: 'lines' }, command ? joiningStep(text, command) : note(text),
    other && line(button(`Start one on ${other.name}`, () => startAgent({ machine: other.name }), { icon: 'PLUS', blocked: blocked() })));
}

const addClaude = (only) => withScript(lazy, ({ membersEdit }) => openWithPin(membersEdit(only)));

// The ways to an agent, the shortest one first: start one, add a Claude that is open, and
// behind a button what can be typed. `machine` is where it is to be, if that is known.
const openWays = new Set();
function beginAgent(machine = null) {
  const owner = machine && otherOf(machine);
  const where = machine ? { machine: machine.name } : {};
  if (owner) return h('div', { key: 'begin', class: 'lines' }, note(`Only ${owner} starts agents there.`), line(button(`Ask ${owner} for an agent`, () => startAgent(where), { icon: 'PLUS', blocked: blocked() })));
  const own = machine ? [machine] : ownMachines();
  // One that can is enough.
  const lacking = own.every(startLack) ? own : [];
  const why = lacking.length ? startLack(lacking[0])[0] : null;
  const key = machine ? machine.name : '';
  const isOpen = openWays.has(key);
  const join = joinCommand();
  return h('div', { key: `begin ${key}`, class: 'lines' },
    h('div', { class: 'line wraps' },
      button('New agent', () => startAgent(where), { 'aria-label': machine ? `New agent on ${machine.name}` : null, icon: 'PLUS', look: 'primary', blocked: blocked() || why }),
      button('Add a Claude that is open', () => addClaude(machine && machine.name), { small: true, blocked: blocked() || (machine && !machine.online && why) || null })),
    lacking.map((one) => lackLine(one, startLack(one))),
    line(button('Other ways', () => {
      if (!openWays.delete(key)) openWays.add(key);
      draw();
    }, { icon: isOpen ? 'CARET_DOWN' : 'CARET_RIGHT', small: true, look: 'bare', 'aria-expanded': String(isOpen) })),
    isOpen && [joiningStep('1. Open a terminal there and run `claude`.', 'claude'),
      joiningStep(`2. Type ${join} in it.`, join), note('It then appears here.'),
      joiningStep('If Claude does not know /murmur, run `murmur plugin install` on that machine. Then start claude again.', 'murmur plugin install')]);
}

// An instruction with a button that copies its command.
const joiningStep = (text, command) => h('div', { key: command, class: 'line' }, grow(note(text)),
  iconButton('COPY', `Copy ${command}`, () => copyText(command, `Copied ${command}`)));
