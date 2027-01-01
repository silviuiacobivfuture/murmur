// Names an agent together with its machine. Two of them can have the same name
// or title, so the machine is never left out and is cut last.

// Whether an agent of another machine in the shown room has the same name.
const isTwin = ({ agent, machine }) => machines().some((other) => other.name !== machine
  && other.agents.some(({ name }) => name === agent));

// Goes beside the title: the machine, or the whole address where the machine
// alone is not enough. With `isFull`, that is also where the title is not the
// name. With only one machine in the room there is nothing to tell apart.
function placeOfName(to, isFull, room = here.id) {
  if (isGroup(to)) return null;
  const { agent, machine } = address(to);
  const isShown = room === here.id;
  const title = titleOf(to, room);
  if (isShown && machines().length < 2) return isFull && title !== agent ? { agent, machine, isQuiet: true } : null;
  const isWhole = isShown && (isTwin({ agent, machine }) || (isFull && title !== agent));
  return { agent: isWhole ? agent : '', machine };
}

const machineIcon = (name) => (machines().some((machine) => machine.name === name && machine.is_this) ? 'DESKTOP' : 'LAPTOP');

// A machine, with its icon. `agent` goes before it, and is cut first.
const placeMark = ({ agent, machine, isQuiet }, kind = '') => h('span', { class: `at ${isQuiet ? 'quiet' : ''} ${kind}` }, !isQuiet && icon(machineIcon(machine), 14),
  agent && word(agent), h('span', { class: 'cut on' }, `${agent ? '@' : ''}${machine}`));

// Beside a name in the head of a message, where that is not the shown agent.
const authorPlace = (author, who) => author && author !== who && placeOfName(author) && placeMark(placeOfName(author));

// The title of an agent and its machine. Options: kind (the class of the title),
// tag, full (see `placeOfName`), room, after (such as "answered you"), grow and whose (see `lookOf`).
function agentName(to, options = {}) {
  const { kind = 'medium', tag = 'span', full = false, room = here.id, after = '', grow: grows = false, whose = false } = options;
  const look = whose && lookOf(to);
  const place = placeOfName(to, full, room);
  // Without a title of its own, the name is not written twice.
  const isWhole = place && place.agent === titleOf(to, room);
  return h('span', { class: `agent-name ${grows ? 'grow' : ''} ${look ? look.paint : ''}`, 'data-tip': isGroup(to) ? null : to },
    look && whoIcon(look),
    h(tag, { class: `${isWhole ? 'whole' : 'cut'} ${kind} ${look ? 'who-name' : ''}` }, isWhole ? placeMark(place, 'is-name') : titleOf(to, room)),
    after && h('span', { class: `after ${kind}` }, after), place && !isWhole && placeMark(place), look && ownerMark(look));
}

// The same inside a sentence, such as "Docs on laptop". Long titles are cut here,
// or the machine would be what does not fit.
function nameIn(to, room = here.id, most = 24) {
  const place = placeOfName(to, false, room);
  const title = titleOf(to, room);
  if (!place) return oneLine(title, most);
  if (!place.agent) return `${oneLine(title, most)} on ${place.machine}`;
  return title === place.agent ? to : `${oneLine(title, most)} (${to})`;
}

// Which machine this page comes from. On a phone the name has to do.
const servedBy = (isShort = false) => {
  const own = machines().find((machine) => machine.is_this);
  return own && h('span', { key: 'served', class: 'at', 'data-tip': 'The machine that this page comes from. It does what you do here' },
    icon('DESKTOP', 14), isShort && h('span', { class: 'hidden' }, 'Served by'), h('span', { class: 'cut on' }, isShort ? own.name : `Served by ${own.name}`));
};
