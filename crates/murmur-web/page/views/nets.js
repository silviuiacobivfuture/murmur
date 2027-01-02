// What is known of the networks this room may live on, and how a change of them ended.
// What is shown is in `room/nets.js`.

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
    case 'move': return `The room belongs to ${net} now. Switch each machine to it`;
    case 'use': return `${thisMachine()} is on ${net} now`;
    default: return allowed ? `${machine} may work on ${net} now` : `Took ${machine} off ${net}`;
  }
}
