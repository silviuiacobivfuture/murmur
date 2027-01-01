// Rooms shared with another person, as far as every view has to know it. The screens are
// in `/share.js`, which comes once there is something to show, see `share.rs`.

const newShares = () => ({
  // By room, or '' if there is only one: what its computer said, { given, got, views, at }.
  rooms: new Map(),
  asked: new Map(),
  // The rooms of others, also those that ended here, see `settleShares`.
  known: new Map(),
  // What a guest wrote and did not send: { text, label }.
  drafts: new Map(),
  // By room and person: what this Human's machines did for them, { list, at, failure }.
  done: new Map(),
  // What waits for the yes of an owner.
  waits: [],
  // The one that is on screen: { key, agent, machine }.
  open: null,
});
const shares = newShares();

const isShared = ({ given, got, views = [] }) => given.length + got.length + views.length > 0;
// A part of the late script, or nothing while nothing is shared.
const sharedPart = (name, ...more) => (shares.known.size || [...shares.rooms.values()].some(isShared) ? latePart(shareScript, name, ...more) : null);

async function loadShare(room) {
  shares.asked.set(room, Date.now());
  try {
    const { state: told } = await call('asks/share', { ask: 'show' }, 25000, room);
    if (!told || state.phase === 'unpaired') return;
    shares.rooms.set(room, { ...told, at: Date.now() });
    shareScript.made?.settleShares();
    draw();
  } catch {
    // What was known stays. The status says whether the computer is there.
  }
}

// The daemon tells of changes only in the shown room, so the others are asked again.
function loadShares(isTimer) {
  const shown = here.id || '';
  const all = [shown, ...rooms().filter(({ id }) => id !== shown).map(({ id }) => id)];
  for (const id of shares.rooms.keys()) if (!all.includes(id)) shares.rooms.delete(id);
  for (const id of all) {
    const rest = id === shown && !isTimer ? 0 : isShared(shares.rooms.get(id) || { given: [], got: [] }) ? 4000 : 30000;
    if (Date.now() - (shares.asked.get(id) || 0) >= rest) loadShare(id);
  }
}
