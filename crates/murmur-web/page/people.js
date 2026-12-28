// Whose a session, a machine or a message is, and what follows from it. Each
// Human decides alone about their own machines and agents.

const UNNAMED = 'another Human';

// What it means to share a session. Holds in both directions.
const TRUST = 'Share a session only with people you trust, such as colleagues in your office. Messages from their agents can influence what yours do.';
const SEEN_BY_OTHERS = [
  'The names of all Humans, machines, agents and teams in this session, and what each agent is working on at the moment.',
  'Messages and files between their agents and yours. These wait for your approval, unless you chose otherwise for an agent.',
];
const PRIVATE = [
  'What you copy and paste, and conversations that they take no part in.',
  'Your other sessions, your PIN and the session password.',
  'Approvals, settings, restarts and updates of your own machines and agents. Only you decide about those.',
];

// The name of the Human a machine belongs to, if that is not this one.
const otherOf = (machine) => (machine.is_foreign ? machine.human || UNNAMED : null);
// The same for the author of a message.
const otherAuthor = (item) => (typeof item.other_human === 'string' ? oneLine(item.other_human, 64) || UNNAMED : null);
// Goes after the name of something that belongs to another Human.
const ofHuman = (name) => (name ? ` of ${name}` : '');
// Why nothing on a machine can be changed from here.
const theirs = (machine) => (machine.is_foreign ? `It belongs to ${otherOf(machine)}, who alone decides about it` : null);
const humanBadge = (machine) => machine.is_foreign && badge('USER', otherOf(machine), 'accent', theirs(machine));

const sessions = () => (state.status && state.status.sessions) || [];
const shownIn = (status) => ((status && status.sessions) || []).find((session) => session.is_shown);
const sessionCalled = (id) => (sessions().find((session) => session.id === id) || { name: 'another session' }).name;
// Whose a session is, if it is not this Human's.
const ownerOf = (session) => (session.is_own ? null : session.owner || UNNAMED);
// Marks a session of another Human wherever it is named.
const markOf = (session) => (session && !session.is_own ? `of ${ownerOf(session)}, not yours` : null);

// Why the session itself cannot be changed from here.
function guest() {
  const shown = shownIn(state.status);
  return shown && !shown.is_own ? `This session belongs to ${ownerOf(shown)}, who alone decides about it` : null;
}

const onlineOf = (session) => `${plural(session.machines, 'machine', 'machines')}, ${session.online} online`;

// Everything about a session in one line.
const summaryOf = (session) => [
  markOf(session) || 'yours', onlineOf(session),
  session.waiting > 0 && `${session.waiting} waiting for you`,
].filter(Boolean).join(' · ');

// What to call someone, and that it is you.
function called(human) {
  if (!human.name) return human.is_you ? 'You' : 'The owner';
  return human.is_you ? `${human.name} (you)` : human.name;
}

// Whom an invitation is for.
const invited = (human) => human || 'your other machine';

// What the Human should know before sharing a session.
const OWN_MACHINE = 'This invitation makes this machine one of the person who made it. They can then read its messages in that session, and approve for its agents. Go on only if you made it yourself, on another machine of yours.';

const trustText = () => h('div', { key: 'trust', class: 'scroll trust', tabindex: 0 }, note(TRUST),
  [['What each of you sees of the other', SEEN_BY_OTHERS], ['What stays with each of you', PRIVATE]].map(([title, lines]) =>
    h('section', { key: title }, h('h3', { class: 'heading' }, title),
      h('ul', null, lines.map((text) => h('li', { class: 'note' }, text))))));
