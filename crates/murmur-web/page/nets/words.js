// What the screens say about a machine on a net, and about a move of a room. The terminal
// and the window have the same words, see `net_list.rs` and `net_move.rs` of murmur-proto.

const NOT_TOLD = 'Tailscale on that machine does not tell murmur its nets. On Linux, run `sudo tailscale set --operator=$USER` there.';
const SILENT = 'That machine did not say it yet. Switch it on, and update murmur on it.';
const UNCLEAR = 'Two nets have the same name there. Switch to it once on that machine, then murmur knows which one it is.';
const NEVER_ACTIVE = 'murmur does not know its server yet. Switch to it once on that machine with `tailscale switch`. Then you can add it.';

// Its words, how good it is, and what to do.
const NET_STATES = {
  active: ['active now', 'good'],
  signed_in: ['signed in', 'plain'],
  not_signed_in: ['not signed in', 'warn'],
  not_told: ['unknown', 'warn', NOT_TOLD],
  silent: ['unknown', 'warn', SILENT],
  unclear: ['perhaps signed in', 'warn', UNCLEAR],
};

const COMES = ['moves', 'is_there'];
const NET_FATES = {
  moves: ['moves'],
  is_there: ['is there already'],
  stays: ['stays, because you left it out'],
  taken_off: ['cannot come: you took it off that net', () => 'Let it work on that net first, in the list of nets.'],
  not_signed_in: ['cannot come: it is not signed in to that net', () => 'Run `tailscale login` on it first. Or switch it later, after you signed in.'],
  off: ['cannot be asked: it is off, or on another net', (net) => `If it is off, switch it on first. Or run \`murmur net move ${net}\` on it later.`],
  not_told: ['unknown: its Tailscale tells murmur nothing', () => NOT_TOLD],
  silent: ['unknown: it did not say its nets yet', () => SILENT],
  unclear: ['unknown: two nets have the same name there', () => UNCLEAR],
  not_yours: ['murmur cannot move it: it belongs to somebody else', () => 'Ask its owner to sign in to that net, and to switch to it after the move.'],
};

const fateWords = (fate) => (NET_FATES[fate] || [fate])[0];
const fateAbout = (fate, net) => { const [, about] = NET_FATES[fate] || []; return about ? about(net) : null; };

// How far a machine is: its words, and what to do.
function stepWords(step, net) {
  if (step === 'there') return ['is there', null];
  if (step === 'went_back') return ['did not come in time, and went back', `Run \`murmur net use ${net}\` on it to try again.`];
  if (step.refused) return [`did not move: ${step.refused.message}`, `To fix it, ${step.refused.fix}.`];
  if (step.left === 'is_there') return ['was there already', null];
  if (step.left) return [fateWords(step.left), fateAbout(step.left, net)];
  return ['moves now', null];
}

const moveTitle = ({ room, to, is_over: isOver }) => `The room ${room} ${isOver ? 'moved' : 'moves'} to ${to}`;

// What the Human should know before the yes.
function moveWarnings({ to, machines: all }) {
  const left = all.filter(({ fate }) => !COMES.includes(fate)).length;
  return [
    'All connections of the machines that move end for a moment, also SSH, remote desktops and the page.',
    all.some(({ loses }) => loses.length) && `A machine uses one net at a time. On ${to}, it cannot reach its rooms on other nets.`,
    left > 0 && `${left === 1 ? '1 machine does' : `${left} machines do`} not come. Agents there get nothing from this room until they are on ${to} too.`,
    all.length > 1 && all.length - left < 2 && 'This machine is then alone in the room.',
  ].filter(Boolean);
}
