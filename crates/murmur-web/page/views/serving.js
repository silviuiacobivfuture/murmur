// The page itself: which machine serves it, and which devices signed in there.

const NO_ROLES = { page_url: null, page: null, leading: { state: 'none' } };
const rolesNow = () => (state.status && state.status.roles) || NO_ROLES;
// Where the page is, and where it could be.
const pageNow = () => rolesNow().page || null;
const roleFacts = (machine) => (machine.online && machine.facts && machine.facts.roles) || null;
const ownMachines = () => machines().filter((machine) => !machine.is_foreign);

// Devices that signed in, until the Human says something about each. One of them cannot
// say about itself that it is known.
const newDevices = () => ((pageNow() || {}).new || []).filter(({ name }) => name !== state.phone);
const deviceKey = ({ device }) => JSON.stringify(device);
const deviceTitle = ({ name }) => `${name} signed in on the page`;
const openDevice = (one) => openOverlay({ kind: 'device', key: deviceKey(one) });

// Closes by itself once the Human has said something about it, on any screen.
function deviceView({ key }) {
  const one = newDevices().find((other) => deviceKey(other) === key);
  return one && [overlayTitle(deviceTitle(one)), deviceCard(one)];
}

function deviceCard(one) {
  const { name, from, machine, at: since, device } = one;
  const reason = blocked() || (isPending(({ key }) => key === deviceKey(one)) ? 'Your answer is on its way' : null);
  const known = () => act({
    kind: 'web', key: deviceKey(one), path: 'web', body: { ask: 'known', device }, failed: 'The notice stays', done: `${name} is yours`,
  });
  // Somebody knows the password, so ending the device is not enough.
  const stranger = () => act({
    kind: 'revoke', key: deviceKey(one), phone: name, path: 'revoke', body: { phone: name }, after: openPassword,
  });
  return [
    note(`Somebody typed the password of murmur on it ${when(since)}, at the address of ${machine}. It came from ${oneLine(from, 60)}. It can see and do what you can on the page.`),
    h('div', { key: 'answers', class: 'outcomes' },
      outcome(button('That was me', known, { icon: 'CHECK', look: 'primary', blocked: reason }), 'The notice goes on all your machines.'),
      outcome(button('That was not me', stranger, { icon: 'X', look: 'danger', blocked: reason }), `It ends ${name} at once. Then choose a new password, because somebody knows the one of now.`)),
  ];
}
