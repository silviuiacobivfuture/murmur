// What waits, in groups by who asks and what for, and the choice of a group, a room
// and a machine. Claude's own questions come first: nothing goes on there before them.

// Its name, icon and tone, its heading, the word in the choice, and what belongs to it.
const SECTIONS = [
  ['claude', 'ROBOT', 'agent', 'Claude asks you', 'Claude asks', 'Questions of your agents. Choose an answer or write one.'],
  ['permission', 'SHIELD_CHECK', 'warn', 'Permissions', 'Permissions', 'An agent wants to use a tool once. Without an answer, murmur denies it after 10 minutes.'],
  ['between', 'ARROWS_LEFT_RIGHT', 'plain', 'Between agents', 'Between agents', 'Messages from one agent to another. They go on only if you allow them.'],
  ['people', 'USER_CHECK', 'guest', 'From people', 'People', 'What another person asks you for. You decide.'],
  ['change', 'CHECK_SQUARE', 'plain', 'Changes and tasks', 'Changes', 'What somebody wants to change, and tasks that need you.'],
  ['murmur', 'GEAR', 'plain', 'From murmur', 'murmur', 'What murmur itself needs from you.'],
];

function sectionOf({ what: { kind, item } }) {
  if (kind === 'dialog') return askOf(item).permission ? 'permission' : 'claude';
  return { question: 'claude', approval: 'between', versions: 'murmur', leaderless: 'murmur', wish: 'people', knock: 'people', net_answer: 'people' }[kind] || 'change';
}

// On which machine it is, or null if it is about the whole room.
const machineOf = ({ what: { item, change } }) => (item && item.machine) || (change && change.machine) || null;

const inSections = (entries) => SECTIONS.flatMap(([id]) => entries.filter((entry) => sectionOf(entry) === id));

// Each part of the choice: where it is kept, and what an entry has of it.
const SIEVE = [['group', sectionOf], ['from', ({ room }) => room], ['machine', machineOf]];

// What is chosen and still there. A choice that nothing is left of ends by itself.
function sifted(all) {
  for (const [name, of] of SIEVE) if (inbox[name] && !all.some((entry) => of(entry) === inbox[name])) inbox[name] = '';
  const fits = (entry, but) => SIEVE.every(([name, of]) => name === but || !inbox[name] || of(entry) === inbox[name]);
  const left = all.filter((entry) => fits(entry));
  if (left.length || !all.length) return { left, fits };
  Object.assign(inbox, { group: '', from: '', machine: '' });
  return { left: all, fits: () => true };
}

// The choice of what is shown. Each says how much there is of it.
function sieveLine(all, fits) {
  if (all.length < 2) return null;
  const choose = (name) => (value) => {
    Object.assign(inbox, { [name]: value, at: null });
    draw();
  };
  // How many there would be of each, with the other two choices as they are.
  const counted = (name, of, options) => {
    const near = all.filter((entry) => fits(entry, name));
    return options.map(([value, label]) => [value, label, near.filter((entry) => of(entry) === value).length]).filter(([value, , count]) => count || inbox[name] === value)
      .map(([value, label, count]) => [value, `${label} ${count}`]).concat([['', `All ${near.length}`]]).sort(([a], [b]) => Boolean(a) - Boolean(b));
  };
  const menu = (name, label, options) => menuButton(`sieve-${name}`, label, (options.find(([value]) => value === inbox[name]) || options[0])[1], options, inbox[name], choose(name));
  const groups = counted('group', sectionOf, SECTIONS.map(([id, , , , short]) => [id, short]));
  const from = [...new Map(all.map(({ room, room_name: name }) => [room, clean(name)]))];
  const places = [...new Set(all.map(machineOf).filter(Boolean))].sort().map((name) => [name, name]);
  const named = (options, name) => options.map(([value, label]) => [value, value ? label : `${name}: ${label.toLowerCase()}`]);
  return h('div', { key: 'sieve', class: 'line wraps sieve' },
    isPhone() ? menu('group', 'What is shown', groups) : segmented('What is shown', groups.map(([value, label]) => [value, null, label]), inbox.group, choose('group')),
    from.length > 1 && menu('from', 'Of which room', named(counted('from', ({ room }) => room, from), 'Rooms')),
    places.length > 1 && menu('machine', 'On which machine', named(counted('machine', machineOf, places), 'Machines')));
}

// Which one is on screen where there is only one, and the way to the others.
const placeIn = (shown) => Math.max(shown.findIndex((entry) => keyOf(entry) === inbox.at), 0);

// After an answer the next one comes to the same place. Until all of the rooms are
// loaded there is no place to keep, so the page opens at the first one. A wide screen
// shows many, and keeps none.
function keepPlace(shown) {
  if (!inbox.items || !isPhone()) return;
  const place = shown.findIndex((entry) => keyOf(entry) === inbox.at);
  if (place >= 0) inbox.place = place;
  else if (shown.length) {
    inbox.place = inbox.at ? Math.min(inbox.place, shown.length - 1) : 0;
    inbox.at = keyOf(shown[inbox.place]);
  }
}

// Goes to the next card, or to the one before. Returns whether there is one.
function stepCard(by) {
  const shown = sifted(inSections(inboxEntries())).left;
  const marked = markedEntry();
  const from = isPhone() ? placeIn(shown) : marked ? shown.findIndex((entry) => keyOf(entry) === keyOf(marked)) : by > 0 ? -1 : shown.length;
  const next = shown[from + by];
  if (!next) return false;
  inbox.at = keyOf(next);
  if (!isPhone()) unfolded.cards = Math.max(unfolded.cards, from + by + 1 - FIRST_CARDS);
  restUntil = Date.now() + SETTLE;
  wantFocus(`card ${keyOf(next)}`);
  // On a phone the line with the way to the others stays where it is.
  setTimeout(() => {
    const seen = isPhone() ? document.querySelector('.choice-line') : document.getElementById(`card ${keyOf(next)}`);
    if (seen && seen.scrollIntoView) seen.scrollIntoView({ block: isPhone() ? 'start' : 'nearest' });
  }, 60);
  return true;
}

function pagerLine(shown) {
  if (shown.length < 2) return null;
  const place = placeIn(shown);
  const step = (by, name, key) => button(name, () => stepCard(by), { key: name, small: !isPhone(), look: 'bare', tip: `${name} (${key})`, blocked: isPhone() && !shown[place + by] ? 'There is no other one' : null });
  return h('div', { key: 'pager', class: 'line pager' }, step(-1, 'Previous', 'K'),
    isPhone() && h('span', { class: 'medium', role: 'status' }, `${place + 1} of ${shown.length}${inbox.more ? '+' : ''}`), step(1, 'Next', 'J'));
}

// A finger that goes to the side over a card, and not up or down, turns it.
const swipe = { x: 0, y: 0, id: null };
document.addEventListener('pointerdown', (event) => {
  const isCard = isPhone() && event.pointerType === 'touch' && event.target.closest && event.target.closest('.home-cards') && !event.target.closest('input, textarea');
  Object.assign(swipe, { x: event.clientX, y: event.clientY, id: isCard ? event.pointerId : null });
});
document.addEventListener('pointerup', (event) => {
  const [across, down] = [event.clientX - swipe.x, event.clientY - swipe.y];
  if (event.pointerId === swipe.id && Math.abs(across) > 60 && Math.abs(down) < 40) stepCard(across < 0 ? 1 : -1);
  swipe.id = null;
});
