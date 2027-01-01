// Enters the room of another Human with the code of an invitation.

// Suggests the name that this machine has already.
const acceptEdit = () => {
  const own = machines().find((machine) => machine.is_this);
  return { kind: 'accept', code: '', machine: own ? own.name : '', on: null, failure: null, waiting: false };
};
// Another machine enters the room. `send` has it carry out the request.
const acceptOn = (machine, send) => ({ ...acceptEdit(), machine, on: machine, send });

// As in murmur-proto: Crockford's alphabet, with a checksum at the end.
const CODE_DIGITS = '0123456789abcdefghjkmnpqrstvwxyz';

// Notices what was cut off or mistyped before anything is sent, so that nobody
// waits in vain. Otherwise it says whose machine this becomes: a new Human's, or
// one of whoever made it.
function invitationFor(typed) {
  const text = typed.replace(/\s+/g, '').toLowerCase();
  if (!text.startsWith('murmur-') || text.length > 400) return null;
  const bytes = [];
  let held = 0;
  let bits = 0;
  for (const letter of text.slice(7).replace(/o/g, '0').replace(/[il]/g, '1')) {
    const digit = CODE_DIGITS.indexOf(letter);
    if (digit < 0) return null;
    held = (held << 5) | digit;
    bits += 5;
    if (bits >= 8) {
      bits -= 8;
      bytes.push(held >> bits);
      held &= (1 << bits) - 1;
    }
  }
  let sum = 0xffff;
  for (const byte of bytes.slice(0, -2)) {
    sum ^= byte << 8;
    for (let bit = 0; bit < 8; bit += 1) sum = ((sum << 1) ^ (sum & 0x8000 ? 0x1021 : 0)) & 0xffff;
  }
  const isWhole = held === 0 && bytes.length > 2 && bytes.at(-2) === sum >> 8 && bytes.at(-1) === (sum & 0xff);
  if (!isWhole) return null;
  return bytes[0] ? 'own' : 'human';
}

function whyNotAccept({ code, machine }) {
  if (!code.trim()) return 'Paste the invitation first';
  if (!invitationFor(code)) return 'This is not a whole invitation';
  if (!machine.trim()) return 'Enter a name for this machine first';
  return nameHint('machine', machine);
}

function acceptView(overlay) {
  const { waiting, failure, code, on } = overlay;
  const missing = whyNotAccept(overlay);
  const isOwn = invitationFor(code) === 'own';
  const reason = blocked() || (waiting ? 'Joining' : missing);
  overlay.submit = () => { if (!reason) submitAccept(overlay); };
  const typed = (id, hint, name) => field(id, hint, overlay[name], (value) => { overlay[name] = value; });
  return [
    overlayTitle(on ? `Accept an invitation on ${on}` : 'Accept an invitation'),
    isOwn ? h('p', { key: 'own', class: 'warn', role: 'alert' }, ownMachineText(on || 'this machine')) : trustText(),
    typed('invitation', 'The invitation you received', 'code'),
    typed('accept-machine', `Name of ${on || thisMachine()} in that room`, 'machine'),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    waiting && faint('Joining. This can take half a minute'),
    !waiting && missing && code.trim() && h('p', { key: 'wrong', class: 'small warn', role: 'alert' }, missing),
    overlayButtons(button(isOwn ? 'I made it, join' : 'Join this room', overlay.submit, { look: 'primary', blocked: reason })),
  ];
}

function submitAccept(overlay) {
  const body = { code: overlay.code.trim(), machine: overlay.machine.trim(), own: invitationFor(overlay.code) === 'own' };
  Object.assign(overlay, { failure: null, waiting: true });
  if (overlay.on) overlay.send({ request: 'accept_invitation', ...body, another: true }, overlay);
  else act({ kind: 'accept', path: 'accept', patience: 90000, body });
}

function refuseAccept(overlay, failure) {
  Object.assign(overlay, { failure, waiting: false });
  wantFocus('invitation');
}
