// The networks this session may live on, as part of the settings. Every change
// asks for the session password, which is held only while its dialog is open.

let netsFailure = null;

async function loadNets() {
  try {
    state.nets = await call('nets');
    netsFailure = null;
  } catch (failure) {
    netsFailure = failure;
  }
  draw();
}

const sameNet = (one, other) => Boolean(one && other) && one.server === other.server && one.tailnet === other.tailnet;

function netSettings() {
  const { nets } = state;
  if (!nets) {
    return card({ key: 'nets' }, netsFailure
      ? [failureLines(netsFailure), line(button('Try again', loadNets))] : note('Loading'));
  }
  const { trusted, active, found } = nets;
  const others = found.filter((net) => !net.trusted && !net.is_active).map((net) => oneLine(net.tailnet, 60));
  const reason = blocked() || guest();
  const isNew = active && !trusted.some((net) => sameNet(net.id, active));
  return card({ key: 'nets' },
    !trusted.length && note('No net is trusted yet, so this session works on any network.'),
    trusted.map((net) => [netLine(net, nets), netMachines(net), h('div', { key: `line ${net.name}`, class: 'divider' })]),
    isNew && h('div', { key: 'new', class: 'line wraps' },
      grow(word(oneLine(active.tailnet, 60), 'medium'), faint(`${thisMachine()} is on it now`)),
      button('Trust this net', () => openOverlay(netEdit('add', { tailnet: oneLine(active.tailnet, 60) })), {
        icon: 'PLUS', blocked: reason,
      })),
    others.length > 0 && note(`Also logged in there: ${others.join(', ')}. Switch to one in Tailscale to trust it.`),
    note(guest() || 'Every change asks for the session password. Machines on different nets cannot reach each other.'));
}

function netLine(net, { session, active }) {
  const { name } = net;
  const isSession = session === name;
  const reason = blocked() || guest();
  const isActive = sameNet(net.id, active);
  const edit = (what) => () => openOverlay(netEdit(what, { net: name, name: what === 'rename' ? name : '' }));
  return [
    h('div', { key: name, class: 'line wraps' },
      grow(word(name, 'medium')),
      !isActive && button('Switch', edit('use'), { blocked: reason, 'aria-label': `Switch ${thisMachine()} to ${name}` }),
      !isSession && button('Move session here', edit('move'), { blocked: reason, 'aria-label': `Move the session to ${name}` }),
      iconButton('PENCIL_SIMPLE', `Rename the net ${name}`, edit('rename'), { blocked: reason }),
      !isSession && iconButton('X', `Stop trusting ${name}`, edit('remove'), { blocked: reason })),
    // Their own line, so that a phone has room for the name.
    h('div', { key: `about ${name}`, class: 'line wraps' },
      isSession && badge('CHECK_CIRCLE', 'Session', 'good'),
      isActive && badge('DESKTOP', `Active on ${thisMachine()}`, 'accent'),
      faint(oneLine(net.id.server, 60))),
  ];
}

const netMachines = (net) => h('div', { key: `machines ${net.name}`, class: 'line wraps' }, faint('Machines'),
  machines().map((machine) => {
    const allowed = net.machines.includes(machine.name);
    const label = allowed ? `Take ${machine.name} off ${net.name}` : `Let ${machine.name} work on ${net.name}`;
    return button(machine.name, () => openOverlay(netEdit('allow', { net: net.name, machine: machine.name, allowed: !allowed })), {
      icon: allowed ? 'CHECK_SQUARE' : 'SQUARE', look: 'bare', small: true, blocked: blocked() || guest(), 'aria-label': label,
    });
  }));

const netEdit = (what, about) => ({
  kind: 'net', what, name: '', ...about, password: '', failure: null, waiting: false,
});

// Title, explanation and the button that does it.
function netTexts({ what, net, machine, allowed, tailnet }) {
  switch (what) {
    case 'add': return ['Trust this net', `${thisMachine()} is on ${tailnet}. The session can move to it once it is trusted.`, 'Trust'];
    case 'rename': return [`Rename the net ${net}`, '', 'Rename'];
    case 'remove': return [`Stop trusting ${net}?`, 'The session can then not move there, and murmur forgets which machines may work on it. The login in Tailscale stays.', 'Stop trusting'];
    case 'move': return [`Move the session to ${net}?`, 'Every machine then has to switch to that net itself. Machines on other nets cannot reach each other.', 'Move session'];
    case 'use': return [`Switch ${thisMachine()} to ${net}?`, 'This page is cut off until this device is on that net too. So are SSH and remote desktop.', 'Switch'];
    default: return allowed
      ? [`Let ${machine} work on ${net}?`, 'The other machines then connect to it there.', 'Allow']
      : [`Take ${machine} off ${net}?`, 'While the session is on that net, no machine connects to it.', 'Take off'];
  }
}

function netChange({ what, net, name, machine, allowed }) {
  switch (what) {
    case 'add': return { change: 'add', name: name.trim() };
    case 'rename': return { change: 'rename', net, name: name.trim() };
    case 'allow': return { change: 'allow', net, machine, allowed };
    default: return { change: what, net };
  }
}

function netView(overlay) {
  const [title, about, label] = netTexts(overlay);
  const named = overlay.what === 'add' || overlay.what === 'rename';
  let missing = null;
  if (overlay.waiting) missing = 'Working on it';
  else if (named && !overlay.name.trim()) missing = 'Enter a name first';
  else if (!overlay.password) missing = 'Enter the session password first';
  const reason = blocked() || missing;
  overlay.submit = () => { if (!reason) submitNet(overlay); };
  return [
    overlayTitle(title),
    about && note(about),
    named && field('net-name', 'Name, such as home', overlay.name, (value) => { overlay.name = value; }),
    field('net-password', 'Session password', overlay.password, (value) => { overlay.password = value; }, {
      type: 'password', autocomplete: 'off',
    }),
    overlay.failure && h('div', { key: 'failure', role: 'alert' }, failureLines(overlay.failure)),
    overlay.waiting && note('This can take half a minute'),
    overlayButtons(button(label, overlay.submit, { look: 'primary', blocked: reason })),
  ];
}

function submitNet(overlay) {
  const { password } = overlay;
  Object.assign(overlay, { password: '', failure: null, waiting: true });
  const change = netChange(overlay);
  act({ kind: 'net', net: change, path: 'nets', body: { change, password }, patience: 60000 });
}

// The answer cannot arrive once the computer has left this device's network.
const NET_GONE = {
  message: 'the connection ended while the computer switched',
  why: 'it is probably on the other net now, and this device is not',
  fix: 'switch this device to that net in the Tailscale app, then open the page again',
};

function refuseNet(overlay, failure) {
  Object.assign(overlay, { failure, waiting: false });
  wantFocus('net-password');
}

function netDone({ change, net, name, machine, allowed }) {
  switch (change) {
    case 'add': return `${name} is a trusted net now`;
    case 'rename': return `Renamed the net ${net} to ${name}`;
    case 'remove': return `${net} is no longer trusted`;
    case 'move': return `The session belongs to ${net} now. Switch each machine to it`;
    case 'use': return `${thisMachine()} is on ${net} now`;
    default: return allowed ? `${machine} may work on ${net} now` : `Took ${machine} off ${net}`;
  }
}
