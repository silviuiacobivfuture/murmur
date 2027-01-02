// The networks this room may live on. The whole list is in the settings, and every dialog
// is in `nets/`, which loads once it is needed.

const editRoomNet = (what, about) => withScript(netScript, ({ edit }) => edit(what, about));
// The machines move with the room if there is one list for all rooms.
const hasOneList = () => Boolean(state.status.login && state.status.login.has_password) && !guest();
const moveHere = (net) => (hasOneList() ? withScript(netScript, ({ move }) => move(shownIn(state.status).id, net)) : editRoomNet('move', { net }));

const sameNet = (one, other) => Boolean(one && other) && one.server === other.server && one.tailnet === other.tailnet;

function netSettings() {
  const { nets } = state;
  if (!nets) {
    return block({ key: 'nets' }, netsFailure
      ? [failureLines(netsFailure), line(button('Try again', loadNets))] : note('Loading'));
  }
  const { trusted, active, found } = nets;
  const others = found.filter((net) => !net.trusted && !net.is_active).map((net) => oneLine(net.tailnet, 60));
  const reason = blocked() || guest();
  const isNew = active && !trusted.some((net) => sameNet(net.id, active));
  return block({ key: 'nets' },
    !trusted.length && note('No net is trusted yet, so this room works on any network.'),
    trusted.map((net) => [netLine(net, nets), netMachines(net)]),
    isNew && h('div', { key: 'new', class: 'line wraps' },
      grow(word(oneLine(active.tailnet, 60), 'medium'), faint(`${thisMachine()} is on it now`)),
      button('Trust this net', () => editRoomNet('add', { tailnet: oneLine(active.tailnet, 60) }), {
        icon: 'PLUS', blocked: reason,
      })),
    others.length > 0 && note(`Also logged in there: ${others.join(', ')}. To trust one, switch to it in Tailscale.`),
    hasOneList() && line(button('All your nets', () => openSettings('nets'), { id: 'all-nets' })),
    note(guest() || 'Every change asks for your murmur password. Machines on different nets cannot reach each other.'));
}

function netLine(net, { room, active }) {
  const { name } = net;
  const isRoom = room === name;
  const reason = blocked() || guest();
  const isActive = sameNet(net.id, active);
  const edit = (what) => () => editRoomNet(what, { net: name, name: what === 'rename' ? name : '' });
  return [
    h('div', { key: name, class: 'line wraps' },
      grow(word(name, 'medium')),
      !isActive && button('Switch', edit('use'), { blocked: reason, 'aria-label': `Switch ${thisMachine()} to ${name}` }),
      !isRoom && button('Move room here', () => moveHere(name), { blocked: reason, 'aria-label': `Move the room to ${name}` }),
      iconButton('PENCIL_SIMPLE', `Rename the net ${name}`, edit('rename'), { blocked: reason }),
      !isRoom && iconButton('TRASH', `Stop trusting ${name}`, edit('remove'), { blocked: reason })),
    // Their own line, so that a phone has room for the name.
    h('div', { key: `about ${name}`, class: 'line wraps' },
      isRoom && badge('CHECK_CIRCLE', 'Room', 'good'),
      isActive && badge('DESKTOP', `Active on ${thisMachine()}`, 'accent'),
      faint(oneLine(net.id.server, 60))),
  ];
}

const netMachines = (net) => h('div', { key: `machines ${net.name}`, class: 'line wraps' }, faint('Machines'),
  machines().map((machine) => {
    const allowed = net.machines.includes(machine.name);
    const label = allowed ? `Take ${machine.name} off ${net.name}` : `Let ${machine.name} work on ${net.name}`;
    return button(machine.name, () => editRoomNet('allow', { net: net.name, machine: machine.name, allowed: !allowed }), {
      icon: allowed ? 'CHECK_SQUARE' : 'SQUARE', look: 'bare', blocked: blocked() || guest(), 'aria-label': label,
    });
  }));
