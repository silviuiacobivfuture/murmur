// What waits for the Human, in all rooms of the computer. It does not depend
// on the room that is shown, so it stays when another one is.
//
// An entry is { room, room_name, what }, where `what` has a kind and, by
// that, an `item`, a `request` or an `agent`.

const newInbox = () => ({
  // Null until it was loaded.
  items: null,
  more: false,
  failure: null,
  // What the Human answered in rooms that are not shown, until it is gone.
  given: new Map(),
  // Answers that were read here, before the computer has noted it.
  read: new Set(),
  // Those that were sent as read because they were on screen, once.
  tried: new Set(),
  // When something last left the list.
  moved: 0,
  // What was answered: { entry, at, said }, newest first. `mine` has what was said here.
  answered: [],
  mine: new Map(),
});
// `group`, `from` and `machine` are what the Human chose to see, and `at` is the card
// that is on screen where there is only one.
const inbox = { ...newInbox(), loading: false, again: false, group: '', from: '', machine: '', at: null, place: 0 };

function forgetInbox() {
  Object.assign(inbox, newInbox());
  notes.clear();
}

const keyOf = ({ room, what }) => {
  const it = what.item || what.request || what.change || what.wish || what.knock;
  return what.asked ? what.asked.id : it ? idOf(it.id) : `${what.kind} ${room}${what.task ? ` ${what.task.key}` : ''}`;
};

async function loadInbox() {
  if (inbox.loading) {
    inbox.again = true;
    return;
  }
  inbox.loading = true;
  try {
    const { items, more } = await call('inbox', undefined, 25000, '');
    if (state.phase !== 'unpaired') fillInbox(items, more);
  } catch (failure) {
    inbox.failure = failure;
  }
  inbox.loading = false;
  draw();
  if (inbox.again) {
    inbox.again = false;
    setTimeout(loadInbox, 200);
  }
}

function fillInbox(items, more) {
  items = items.map(ofThisRoom);
  const keys = new Set(items.map(keyOf));
  const isGone = (entry) => !keys.has(keyOf(entry));
  noteAnswered(isGone);
  if (blocking().some(isGone)) {
    inbox.moved = Date.now();
    setTimeout(draw, REST + 20);
  }
  Object.assign(inbox, { items, more, failure: null });
  for (const known of [inbox.given, inbox.read, inbox.tried]) {
    for (const key of known.keys()) if (!keys.has(key)) known.delete(key);
  }
}

// Keeps what left the list. What murmur needed itself is no answer of anybody.
function noteAnswered(isGone) {
  const gone = waitingItems().filter((entry) => !['answer', 'update', 'versions', 'leaderless'].includes(entry.what.kind) && isGone(entry))
    .map((entry) => ({ entry, at: Date.now(), said: inbox.mine.get(keyOf(entry)) || null }));
  for (const { entry } of gone) inbox.mine.delete(keyOf(entry));
  if (inbox.items && gone.length) inbox.answered = [...gone.reverse(), ...inbox.answered].slice(0, 20);
}

// What the Human answered on this page, in words.
function noteMine({ kind, key, room, change, info, allow, reply, body, item, said }) {
  const yes = (word, no) => (allow ? word : no);
  const [of, text] = {
    decide: () => [change.message, change.allow ? 'Allowed here' : 'Denied here'],
    change: () => [info && idOf(info.id), yes('Allowed here', 'You said no here')],
    'role-answer': () => [key, yes('Accepted here', 'Refused here')],
    answer: () => [key, `You answered here: ${oneLine(body.text, 200)}`],
    task: () => [`task ${room || here.id} ${key}`, `${said} here`],
    dialog: () => [key, reply.picks ? `You answered here: ${picksText(askOf(item).questions, reply.picks)}` : reply.allow ? 'Allowed once here' : 'Denied here'],
  }[kind]?.() || [];
  if (of) inbox.mine.set(of, text);
}
const picksText = (questions, picks) => oneLine(picks.map(({ options, other }, index) =>
  [...options.map((place) => questions[index].options[place].label), other].filter(Boolean).join(', ')).join(' · '), 200);

// The next card comes under the finger that answered the last one. So for this
// long after that, a second tap does nothing.
const REST = 450;
const isSettling = () => Date.now() - inbox.moved < REST;

// What this room's status says, as long as the list was not loaded.
function ownItems() {
  if (!state.status) return [];
  const { approvals, questions, room } = state.status;
  const { leading } = rolesNow();
  const entry = (what) => ({ room: here.id, room_name: room, what });
  return [
    ...approvals.map((item) => entry({ kind: 'approval', item })),
    ...(state.status.changes || []).map((change) => entry({ kind: 'change', change })),
    ...questions.map((item) => entry({ kind: 'question', item })),
    ...openDialogs().map((item) => entry({ kind: 'dialog', item })),
    ...roleRequests().map((request) => entry({ kind: 'role', request })),
    ...(leading.state === 'away' ? [entry({ kind: 'leaderless', agent: leading.agent, since: leading.since })] : []),
  ];
}

// Whether this page knows what an entry is.
const isKnown = ({ what: { kind, item } }) => ({
  approval: () => messageOf(item), question: () => item.event.question, answer: () => item.event.answer,
  dialog: () => item.event.dialog, role: () => true, change: () => true, leaderless: () => true,
  task: () => true, versions: () => true, update: () => true, context: () => true, wish: () => true, knock: () => true, net_answer: () => true,
}[kind] || (() => false))();

// With a single room the status names none, so the page does not know its ID.
const isOnlyOne = () => Boolean(state.status) && !rooms().length;
const ofThisRoom = (entry) => (isOnlyOne() ? { ...entry, room: here.id } : entry);
const waitingItems = () => (inbox.items || ownItems()).filter(isKnown).map(ofThisRoom);

// The status of the shown room can be newer than the list.
function isPast({ room, what: { kind, item, change, task } }) {
  if (room !== here.id || !state.status) return false;
  if (kind === 'leaderless') return !isLeaderless();
  if (kind === 'change') return inbox.given.has(idOf(change.id));
  if (kind === 'task') return !openTasks().some(({ key }) => key === task.key);
  if (kind === 'versions') return !versionsNow();
  return kind === 'dialog' && !openDialogs().some((other) => idOf(other.id) === idOf(item.id));
}

const isPermission = ({ what }) => what.kind === 'dialog' && Boolean(askOf(what.item).permission);

// What stands still until the Human answers, oldest first. Permissions are before
// all others, because they are denied if nobody answers for 10 minutes, and
// different versions before those, because they hold up the rest. Takeovers are
// not among them, see `takeoverBar`, nor is what can wait, see `updatesPart`.
function blocking() {
  const open = waitingItems().filter((entry) => !['answer', 'role', 'update'].includes(entry.what.kind) && !isPast(entry));
  const versions = open.filter(({ what }) => what.kind === 'versions' && isOpenVersions(what.versions));
  const others = open.filter(({ what }) => what.kind !== 'versions');
  return [...versions, ...others.filter(isPermission), ...others.filter((entry) => !isPermission(entry))];
}
// All that the Inbox has: these, and machines that take over.
const inboxEntries = () => [...blocking(), ...takeovers().map(({ request, room = here.id }) => ({ room, room_name: roomCalled(room), what: { kind: 'role', request } }))];
const newAnswers = () => waitingItems().filter((entry) => entry.what.kind === 'answer' && !inbox.read.has(keyOf(entry)));

// The Human's answer to a message, while it is on its way to the other machine.
const givenAnswer = (key) => waitingAnswer(key) || inbox.given.get(key);

const answererOf = ({ what: { item } }) => currentAddress(hex(item.id.author), { agent: item.event.answer.from, machine: item.machine });

async function markRead(entries, isAsked) {
  const byRoom = new Map();
  for (const entry of entries) {
    byRoom.set(entry.room, [...(byRoom.get(entry.room) || []), entry]);
    inbox.read.add(keyOf(entry));
    inbox.tried.add(keyOf(entry));
  }
  draw();
  await Promise.all([...byRoom].map(async ([room, list]) => {
    try {
      await call('read', { answers: list.map(({ what }) => what.item.id) }, 25000, room);
    } catch (failure) {
      for (const entry of list) inbox.read.delete(keyOf(entry));
      if (isAsked) addProblem('The answers still count as new', failure);
    }
  }));
  loadInbox();
}

// An answer is read once its conversation, or its agent's work, is on screen.
function noteRead() {
  const who = openedWith();
  if (!who || document.hidden || !isOnline() || !state.status || (state.view === 'Messages' && !log.loaded)) return;
  const isShown = (entry) => entry.room === here.id && !inbox.tried.has(keyOf(entry))
    && [answererOf(entry), `@${entry.what.item.event.answer.team}`].includes(who);
  const seen = newAnswers().filter(isShown);
  if (seen.length) markRead(seen, false);
}
