// The one list of nets in the settings: each of the Human's machines on each net, the nets
// that murmur found, and how far a move of a room is.

const nets = { list: null, failure: null, at: 0, busy: false, lost: false };
// Each look asks Tailscale, so it is not done all the time.
const NETS_FRESH = 15000;
const WHILE_MOVING = 2000;

async function loadList() {
  Object.assign(nets, { busy: true, at: Date.now() });
  try {
    Object.assign(nets, { list: await call('asks/login', { ask: 'nets' }), failure: null, lost: false });
  } catch (failure) {
    // While a room moves, the computer is away for a moment. Or it went where this device is not.
    nets.lost = failure === OFFLINE && isMoving();
    if (!nets.lost) nets.failure = failure;
  }
  nets.busy = false;
  if (isMoving()) setTimeout(loadList, WHILE_MOVING);
  draw();
}
const isMoving = () => Boolean(nets.list && nets.list.moving && !nets.list.moving.is_over);
const refresh = () => { if (!nets.busy && !isMoving() && Date.now() - nets.at > NETS_FRESH) setTimeout(loadList); };

function netsPart() {
  refresh();
  const { list, failure } = nets;
  if (!list) {
    if (!failure) return faint('Looking at your nets');
    return [failureLines(failure), line(button('Try again', loadList, { blocked: blocked() }))];
  }
  return block({ key: 'all-nets', class: 'state-lines' },
    list.moving && movingLines(list.moving),
    list.new.map(newNet),
    !list.nets.length && note('You have no net yet, so your rooms work on any network.'),
    list.nets.map(oneNet),
    (list.without || []).length > 0 && note(`Rooms on none of these nets: ${roomNames(list.without)}`),
    (list.guest || []).map(({ room, net }) => note(`You are a guest in ${room}, on ${net || 'no net'}.`)),
    note('The list counts for all your rooms and machines. Every change asks for your murmur password. A machine uses one net at a time.'));
}

const roomNames = (all) => all.map(({ name, is_here: isHere }) => (isHere ? name : `${name} (not on this machine)`)).join(', ');

function oneNet(net) {
  const { name, id, rooms: on, machines: all } = net;
  const reason = blocked();
  const edit = (what, more) => () => editNet(what, { net: name, ...more });
  const mine = all.find((one) => one.is_this);
  const others = (nets.list.nets.flatMap((one) => (one.name === name ? [] : one.rooms)).concat(nets.list.without || [])).filter((room) => room.is_here);
  return h('div', { key: `net ${name}`, class: 'lines' },
    h('div', { class: 'line wraps' },
      grow(h('h3', { class: 'medium cut' }, name)),
      others.length > 0 && menuButton(`net-move-${name}`, `Move a room to ${name}`, 'Move a room here', others.map((room) => [room.id, room.name, `To ${name}. First you see what happens.`, null, reason]), null, (room) => openMove(room, name), null, true),
      iconButton('PENCIL_SIMPLE', `Rename the net ${name}`, edit('rename', { name }), { blocked: reason }),
      iconButton('TRASH', `Remove the net ${name}`, edit('remove'), { blocked: reason || (on.length ? 'A room is on it. Move the room first' : null) })),
    faint(`${oneLine(id.tailnet, 60)} on ${oneLine(id.server, 60)}`),
    note(on.length ? `Rooms: ${roomNames(on)}` : 'No room is on it.'),
    all.map((machine) => netMachine(machine, name, reason)),
    mine && mine.state === 'signed_in' && line(button('Switch this machine', edit('use'), { blocked: reason, 'aria-label': `Switch ${mine.name} to ${name}` })));
}

function netMachine(machine, net, reason) {
  const { name, is_this: isThis, online, state: how, seen, is_off: isOff } = machine;
  const [words, tone, about] = NET_STATES[how] || ['unknown', 'warn'];
  const wasIn = ['active', 'signed_in'].includes(how) ? '. It was signed in' : '';
  const shown = online ? words : `${seen ? `off, seen ${when(seen)}` : 'off or unknown'}${wasIn}`;
  return h('div', { key: `${net} ${name}` },
    h('div', { class: 'line wraps' },
      grow(word(isThis ? `${name} (this machine)` : name, 'medium'), badge(online && how === 'active' ? 'CHECK_CIRCLE' : 'DESKTOP', shown, online ? tone : 'plain')),
      button(isOff ? 'Let it work here' : 'Take off', () => editNet('allow', { net, machine: name, allowed: isOff }), {
        small: true, look: 'bare', blocked: reason, 'aria-label': isOff ? `Let ${name} work on ${net}` : `Take ${name} off ${net}`,
      })),
    isOff && note('You took it off this net.'),
    online && about && note(about));
}

function newNet({ net, machines: on, is_ignored: isIgnored }) {
  const name = oneLine(net.tailnet, 60);
  const where = on.join(', ');
  const reason = blocked();
  const add = button('Add', () => editNet('add_found', { found: { server: net.server, tailnet: net.tailnet }, tailnet: name }), {
    small: true, look: isIgnored ? '' : 'primary', blocked: reason || (net.server ? null : 'murmur does not know its server yet'), 'aria-label': `Add the net ${name}`,
  });
  return h('div', { key: `new ${net.server} ${net.tailnet}`, class: 'lines' },
    h('div', { class: 'line wraps' },
      grow(word(isIgnored ? `You ignore the net ${name}` : `New net found on ${where}`, 'medium')),
      add, !isIgnored && button('Ignore', () => ignoreNet(net), { small: true, blocked: reason, 'aria-label': `Ignore the net ${name}` })),
    note(isIgnored ? `Found on ${where}.` : name),
    !net.server && !isIgnored && note(NEVER_ACTIVE));
}

async function ignoreNet({ tailnet, server }) {
  try {
    nets.list = await call('asks/login', { ask: 'ignore_net', net: server ? { tailnet, server } : { tailnet } });
    addDone(`murmur does not offer ${oneLine(tailnet, 60)} again`);
  } catch (failure) {
    addProblem('The net is still offered', failure);
  }
  draw();
}

function movingLines(moving) {
  return h('div', { key: 'moving', class: 'lines', role: 'status' },
    h('h3', { class: 'medium' }, moveTitle(moving)),
    moveSteps(moving),
    moving.back && line(button(`Take it back to ${moving.back}`, openBack, { id: 'net-back', blocked: blocked() })));
}

const moveSteps = (moving) => [
  moving.machines.map(({ name, state: step }) => {
    const [words, about] = stepWords(step, moving.to);
    return h('div', { key: name }, h('p', { class: 'line wraps' }, word(name, 'medium'), h('span', null, words)), about && note(about));
  }),
  !moving.is_over && note('This can take two minutes. A machine that does not come goes back by itself.'),
  nets.lost && !moving.is_over && failureLines(NET_GONE),
];
