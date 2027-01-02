// The rules for names, the same as in `murmur-core/src/name.rs`. The cases in
// `murmur-core/tests/names.txt` run through both.

const MAX_NAME = 63;
const isLabel = (text) => /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/.test(text);
const isRecipient = (text) => {
  const parts = text.split('@');
  return parts.length === 2 && isLabel(parts[1]) && (parts[0] === '' || isLabel(parts[0]));
};
// What of a text can be in a name. May be empty.
const toLabel = (text) =>
  text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-/, '').slice(0, MAX_NAME).replace(/-+$/, '');

const NAME_EXAMPLES = {
  agent: 'api', machine: 'desk', room: 'home', Human: 'ann', net: 'office', device: 'phone', template: 'build',
};
// Also what looks like it, such as `1ead`.
const plainName = (name) => name.replaceAll('-', '').replace(/[0134]/g, (digit) => ({ 0: 'o', 1: 'l', 3: 'e', 4: 'a' })[digit]);
const isReserved = (name) => ['lead', 'orchestrator'].includes(plainName(name));
const isMurmurs = (name) => plainName(name).replaceAll('rn', 'm') === 'murmur';
const isHumans = (name) => plainName(name).replaceAll('rn', 'm') === 'human';
const isRouters = (name) => plainName(name) === 'router';

function freeName(base, isTaken) {
  let name = base;
  for (let number = 2; isTaken(name); number += 1) {
    const end = `-${number}`;
    name = base.slice(0, MAX_NAME - end.length).replace(/-+$/, '') + end;
  }
  return name;
}

function visibleLetter(letter) {
  if (letter === ' ') return 'A space';
  const code = letter.codePointAt(0).toString(16).toUpperCase().padStart(4, '0');
  return /[\p{C}\p{Z}\s]/u.test(letter) ? `The hidden character U+${code}` : `"${letter}"`;
}

// `what` is a key of NAME_EXAMPLES. Gives `{ name }`, or `{ code, says, free }`.
// `leads`: this agent leads the room, and so may be called lead.
function checkName(what, text, { taken = [], now = null, leads = false } = {}) {
  const typed = text.trim();
  const isForLead = (name) => what === 'agent' && !leads && isReserved(name);
  const isForMurmur = (name) => ['agent', 'machine', 'Human'].includes(what) && isMurmurs(name);
  const isForHuman = (name) => ['agent', 'machine'].includes(what) && isHumans(name);
  const isForRouter = (name) => what === 'agent' && isRouters(name);
  const isForAll = (name) => what === 'agent' && name === 'all';
  const refuse = (code, says) => {
    const base = toLabel(typed);
    const start = !base || isForLead(base) || isForMurmur(base) || isForHuman(base) || isForRouter(base) || isForAll(base) ? NAME_EXAMPLES[what] : base;
    return { code, says, free: freeName(start, (name) => taken.includes(name) || name === now) };
  };
  if (!typed) return refuse('name.empty', 'Type a name');
  const wrong = [...typed].find((letter) => !/[a-z0-9-]/.test(letter));
  if (wrong) {
    return refuse('name.character', `${visibleLetter(wrong)} cannot be in a name, only a to z, digits and hyphens`);
  }
  if (/^-|-$/.test(typed)) return refuse('name.hyphen', 'A name cannot start or end with a hyphen');
  if (typed.length > MAX_NAME) {
    return refuse('name.too_long', `A name has at most ${MAX_NAME} characters, not ${typed.length}`);
  }
  if (typed === now) return refuse('name.same', 'This is its name already');
  if (isForLead(typed)) return refuse('agent.name_reserved', 'Only the lead of a room can be called lead');
  if (isForMurmur(typed)) return refuse('name.reserved', 'Only murmur itself can be called murmur');
  if (isForHuman(typed)) return refuse('name.reserved', 'Only the Human can be called human');
  if (isForRouter(typed)) return refuse('name.reserved', 'Only the router can be called router');
  if (isForAll(typed)) return refuse('name.reserved', '@all is every agent, so none can be called all');
  if (taken.includes(typed)) {
    const group = what === 'device' ? 'phone' : what.toLowerCase();
    return refuse(`${group}.name_taken`, `Another ${what} is already called ${typed}`);
  }
  return { name: typed };
}

// For below the field: what is wrong and what could be typed, or null.
function nameHint(what, text, known) {
  const { says, free } = checkName(what, text, known);
  return says ? `${says}. ${free} is free` : null;
}

// What `checkedField` says about a name.
function wrongName(what, text, known) {
  const { code, says, free } = checkName(what, text, known);
  return code && code !== 'name.same' ? { what: says, instead: free } : null;
}

// An address with or without its port, or null.
function throughOf(text) {
  const [, four, six, port] = /^(?:(\d+\.\d+\.\d+\.\d+)|\[?([0-9a-f:]*:[0-9a-f:]*)\]?)(?::(\d+))?$/i.exec(text.trim().replace(/^([0-9a-f:]*:[0-9a-f:]*)$/i, '[$1]')) || [];
  return four || six ? `${four || `[${six}]`}:${port || 47800}` : null;
}

// The daemon asks for as many characters of a password.
const SHORTEST = 10;
