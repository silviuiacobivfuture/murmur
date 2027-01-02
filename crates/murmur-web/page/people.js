// Whose a room, a machine or a message is, and what follows from it. Each
// Human decides alone about their own machines and agents.

const UNNAMED = 'another Human';

// What it means to share a room. Holds in both directions.
const TRUST = 'Share a room only with people you trust, such as colleagues in your office. Messages from their agents can influence what yours do.';
const SEEN_BY_OTHERS = [
  'The names of all Humans, machines and agents in this room, and what each agent is working on now.',
  'Messages and files between their agents and yours. These wait for your approval, unless you chose otherwise for an agent.',
];
const PRIVATE = [
  'What you copy and paste, and chats that they take no part in.',
  'Your other rooms, your PIN and your murmur password.',
  'Approvals, settings, restarts and updates of your own machines and agents. Only you decide about those.',
];

// The name of the Human a machine belongs to, if that is not this one.
const otherOf = (machine) => (machine.is_foreign ? machine.human || UNNAMED : null);
// The same for the author of a message.
const otherAuthor = (item) => (typeof item.other_human === 'string' ? oneLine(item.other_human, 64) || UNNAMED : null);

// Who wrote what counts as the Human's own: a person with access, or they themselves.
const ownAuthor = (item) => (typeof item.by_guest === 'string' ? `${oneLine(item.by_guest, 64)}, for you` : 'You');
// Goes after the name of something that belongs to another Human.
const ofHuman = (name) => (name ? ` of ${name}` : '');
// Why nothing on a machine can be changed from here.
const theirs = (machine) => (machine.is_foreign ? `It belongs to ${otherOf(machine)}, who alone decides about it` : null);
const humanBadge = (machine) => machine.is_foreign && badge('USER', otherOf(machine), 'guest', theirs(machine));

const humans = () => (state.status && state.status.humans) || [];
const rooms = () => (state.status && state.status.rooms) || [];
const shownIn = (status) => ((status && status.rooms) || []).find((room) => room.is_shown);
const roomCalled = (id) => (rooms().find((room) => room.id === id) || { name: 'another room' }).name;
// Whose a room is, if it is not this Human's.
const ownerOf = (room) => (room.is_own ? null : room.owner || UNNAMED);
// Marks a room of another Human wherever it is named.
const markOf = (room) => (room && !room.is_own ? `of ${ownerOf(room)}, not yours` : null);

// Why the room itself cannot be changed from here.
function guest() {
  const shown = shownIn(state.status);
  return shown && !shown.is_own ? `This room belongs to ${ownerOf(shown)}, who alone decides about it` : null;
}

const onlineOf = (room) => `${plural(room.machines, 'machine', 'machines')}, ${room.online} online`;

// Everything about a room in one line.
const summaryOf = (room) => [
  markOf(room) || 'yours', onlineOf(room),
  room.waiting > 0 && `${room.waiting} waiting for you`,
].filter(Boolean).join(' · ');

// What to call someone, and that it is you.
function called(human) {
  if (!human.name) return human.is_you ? 'You' : 'The owner';
  return human.is_you ? `${human.name} (you)` : human.name;
}

// Whom an invitation is for.
const invited = (human) => human || 'your other machine';

// What the Human should know before sharing a room.
const ownMachineText = (machine) => `This invitation makes ${machine} one of the person who made it. They can then read its messages in that room, and approve for its agents. If you did not make it yourself on another machine of yours, stop.`;

const trustText = () => h('div', { key: 'trust', class: 'scroll trust', tabindex: 0 }, note(TRUST),
  [['What each of you sees of the other', SEEN_BY_OTHERS], ['What stays with each of you', PRIVATE]].map(([title, lines]) =>
    h('section', { key: title }, h('h3', { class: 'heading' }, title),
      h('ul', null, lines.map((text) => h('li', { class: 'note' }, text))))));
