// What waits for the Human, in all sessions of the computer. It does not depend
// on the session that is shown, so it stays when another one is.
//
// An entry is { session, session_name, what }, where `what` has a kind and, by
// that, an `item`, a `request` or an `agent`.

const newInbox = () => ({
  // Null until it was loaded.
  items: null,
  more: false,
  failure: null,
  // What the Human answered in sessions that are not shown, until it is gone.
  given: new Map(),
  // Answers that were read here, before the computer has noted it.
  read: new Set(),
  // Those that were sent as read because they were on screen, once.
  tried: new Set(),
  // When something last left the list.
  moved: 0,
});
const inbox = { ...newInbox(), loading: false, again: false };

function forgetInbox() {
  Object.assign(inbox, newInbox());
  notes.clear();
}

const keyOf = ({ session, what }) => (what.item || what.request
  ? idOf((what.item || what.request).id) : `${what.kind} ${session}`);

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
  const keys = new Set(items.map(keyOf));
  const isGone = (entry) => !keys.has(keyOf(entry));
  if (blocking().some(isGone)) {
    inbox.moved = Date.now();
    setTimeout(draw, REST + 20);
  }
  Object.assign(inbox, { items, more, failure: null });
  for (const known of [inbox.given, inbox.read, inbox.tried]) {
    for (const key of known.keys()) if (!keys.has(key)) known.delete(key);
  }
}

// The next card comes under the finger that answered the last one. So for this
// long after that, a second tap does nothing.
const REST = 450;
const isSettling = () => Date.now() - inbox.moved < REST;

// What this session's status says, as long as the list was not loaded.
function ownItems() {
  if (!state.status) return [];
  const { approvals, questions, session } = state.status;
  const { leading } = rolesNow();
  const entry = (what) => ({ session: here.id, session_name: session, what });
  return [
    ...approvals.map((item) => entry({ kind: 'approval', item })),
    ...questions.map((item) => entry({ kind: 'question', item })),
    ...openDialogs().map((item) => entry({ kind: 'dialog', item })),
    ...roleRequests().map((request) => entry({ kind: 'role', request })),
    ...(leading.state === 'away' ? [entry({ kind: 'leaderless', agent: leading.agent, since: leading.since })] : []),
  ];
}

// Whether this page knows what an entry is.
const isKnown = ({ what: { kind, item } }) => ({
  approval: () => messageOf(item), question: () => item.event.question, answer: () => item.event.answer,
  dialog: () => item.event.dialog, role: () => true, leaderless: () => true,
}[kind] || (() => false))();

// With a single session the status names none, so the page does not know its ID.
const isOnlyOne = () => Boolean(state.status) && !sessions().length;
const waitingItems = () => (inbox.items || ownItems()).filter(isKnown)
  .map((entry) => (isOnlyOne() ? { ...entry, session: here.id } : entry));

// The status of the shown session can be newer than the list.
function isPast({ session, what: { kind, item } }) {
  if (session !== here.id || !state.status) return false;
  if (kind === 'leaderless') return !isLeaderless();
  return kind === 'dialog' && !openDialogs().some((other) => idOf(other.id) === idOf(item.id));
}

const isPermission = ({ what }) => what.kind === 'dialog' && Boolean(askOf(what.item).permission);

// What stands still until the Human answers, oldest first. Permissions are before
// all others, because they are denied if nobody answers for 10 minutes. Takeovers
// are not among them, see `takeoverBar`.
function blocking() {
  const open = waitingItems().filter((entry) => !['answer', 'role'].includes(entry.what.kind) && !isPast(entry));
  return [...open.filter(isPermission), ...open.filter((entry) => !isPermission(entry))];
}
const newAnswers = () => waitingItems().filter((entry) => entry.what.kind === 'answer' && !inbox.read.has(keyOf(entry)));

// The Human's answer to a message, while it is on its way to the other machine.
const givenAnswer = (key) => waitingAnswer(key) || inbox.given.get(key);

const answererOf = ({ what: { item } }) => currentAddress(hex(item.id.author), { agent: item.event.answer.from, machine: item.machine });

async function markRead(entries, isAsked) {
  const bySession = new Map();
  for (const entry of entries) {
    bySession.set(entry.session, [...(bySession.get(entry.session) || []), entry]);
    inbox.read.add(keyOf(entry));
    inbox.tried.add(keyOf(entry));
  }
  draw();
  await Promise.all([...bySession].map(async ([session, list]) => {
    try {
      await call('read', { answers: list.map(({ what }) => what.item.id) }, 25000, session);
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
  const isShown = (entry) => entry.session === here.id && !inbox.tried.has(keyOf(entry))
    && [answererOf(entry), `@${entry.what.item.event.answer.team}`].includes(who);
  const seen = newAnswers().filter(isShown);
  if (seen.length) markRead(seen, false);
}
