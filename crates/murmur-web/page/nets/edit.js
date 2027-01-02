// The dialog of one change of the nets. It asks for your murmur password, which is held
// only while it is open.

const editNet = (what, about) => openOverlay(netEdit(what, about));
const netEdit = (what, about) => ({
  kind: 'net', view: netView, what, name: '', ...about, password: '', failure: null, waiting: false,
});

// Title, explanation and the button that does it.
function netTexts({ what, net, machine, allowed, tailnet }) {
  switch (what) {
    case 'add_found': return [`Add the net ${tailnet}`, 'Give it a name. It counts for all your rooms and machines.', 'Add'];
    case 'add': return ['Trust this net', `${thisMachine()} is on ${tailnet}. The room can move to it once it is trusted.`, 'Trust'];
    case 'rename': return [`Rename the net ${net}`, '', 'Rename'];
    case 'remove': return [`Stop trusting ${net}?`, 'The room can then not move there, and murmur forgets which machines may work on it. The login in Tailscale stays.', 'Stop trusting'];
    case 'move': return [`Move the room to ${net}?`, 'Every machine then has to switch to that net itself. Machines on other nets cannot reach each other.', 'Move room'];
    case 'use': return [`Switch ${thisMachine()} to ${net}?`, 'This page is cut off until this device is on that net too. So are SSH and remote desktop.', 'Switch'];
    default: return allowed
      ? [`Let ${machine} work on ${net}?`, 'The other machines then connect to it there.', 'Allow']
      : [`Take ${machine} off ${net}?`, 'While the room is on that net, no machine connects to it.', 'Take off'];
  }
}

function netChange({ what, net, name, machine, allowed, found }) {
  switch (what) {
    case 'add_found': return { change: what, net: found, name: name.trim() };
    case 'add': return { change: 'add', name: name.trim() };
    case 'rename': return { change: 'rename', net, name: name.trim() };
    case 'allow': return { change: 'allow', net, machine, allowed };
    default: return { change: what, net };
  }
}

function netView(overlay) {
  const [title, about, label] = netTexts(overlay);
  const named = ['add', 'add_found', 'rename'].includes(overlay.what);
  let missing = null;
  if (overlay.waiting) missing = 'Working on it';
  else if (named && !overlay.name.trim()) missing = 'Enter a name first';
  else if (!overlay.password) missing = 'Enter your murmur password first';
  const reason = blocked() || missing;
  overlay.submit = () => { if (!reason) submitNet(overlay); };
  return [
    overlayTitle(title),
    about && note(about),
    named && field('net-name', 'Name, such as home', overlay.name, (value) => { overlay.name = value; }),
    field('net-password', 'Murmur password', overlay.password, (value) => { overlay.password = value; }, {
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
  // A net that was found is told like any other new one.
  const told = change.change === 'add_found' ? { change: 'add', name: change.name } : change;
  act({ kind: 'net', net: told, path: 'nets', body: { change, password }, patience: 60000, after: () => { nets.at = 0; } });
}
