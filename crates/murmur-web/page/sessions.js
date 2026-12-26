// Goes from one session to another. The page shows one at a time. What the
// Human has written stays with its session.

const BUSY = 'Wait until what you asked for is done';
const REMEMBERED = 'murmur-session';
// The daemon's code when this machine is not in the session any more.
const GONE = 'session.unknown';

const here = {
  // The ID of the session that is shown. Every request names it, so nothing the
  // Human does can end up in another one. Null until the computer has said
  // which one it shows by itself.
  id: null,
  // Counts the changes, to recognise answers that come from the session before.
  turn: 0,
  // One that was just joined, to be shown next.
  entered: null,
  // What was written in the sessions that are not shown, by ID.
  elsewhere: new Map(),
};

// Pairing is for the whole page.
const apiPath = (path) => (here.id && path !== 'pair' ? `/api/${here.id}/${path}` : `/api/${path}`);

// For this tab only, so that two tabs can show two sessions.
function rememberSession() {
  try {
    if (here.id) sessionStorage.setItem(REMEMBERED, here.id);
    else sessionStorage.removeItem(REMEMBERED);
  } catch {
    // It still applies until the page is closed.
  }
}

function recallSession() {
  try {
    const id = sessionStorage.getItem(REMEMBERED);
    if (/^[0-9a-f]{32}$/.test(id)) here.id = id;
  } catch {
    // The usual one is shown.
  }
}

// What waits for the Human in the sessions that are not shown.
const waitingElsewhere = () => sessions().reduce((sum, { is_shown: shown, waiting }) => sum + (shown ? 0 : waiting), 0);

// Why the page has to stay with its session now. An answer would otherwise
// arrive in the wrong one.
const mustStay = () => (pending.size ? BUSY : null);

// Whether this session's PIN protects the page as well.
const isHome = () => !sessions().length || sessions()[0].is_shown;

function switchSession(id) {
  if (!mustStay() && here.id !== id) showSession(id);
}

// Shows a session that was just joined, and what became of joining it.
function showEntered() {
  if (!here.entered || mustStay()) return;
  const { done } = notices;
  switchSession(here.entered);
  here.entered = null;
  notices.done = done;
}

// Learns which session the computer shows if none was chosen.
function noteSession(status) {
  const shown = shownIn(status);
  if (!shown || here.id === shown.id) return;
  here.id = shown.id;
  Object.assign(talk, here.elsewhere.get(shown.id));
  here.elsewhere.delete(shown.id);
  rememberSession();
}

// The computer does not know the shown session any more, so this goes to the
// usual one.
function sessionGone(failure) {
  const waiting = [...pending.values()];
  pending.clear();
  // Saving a file tells its own result.
  for (const action of waiting) if (action.kind !== 'save') refused(action, failure);
  const name = (state.status && state.status.session) || 'The session';
  showSession(null);
  addProblem(`${name} is not on this machine any more`, {
    code: failure.code,
    message: 'the page shows another session now',
    why: 'this machine left that session or was removed from it',
    fix: 'to come back, join it again or ask its owner for an invitation',
  });
}

function showSession(id) {
  disconnect();
  if (here.id) here.elsewhere.set(here.id, { ...talk });
  Object.assign(talk, newTalk(), here.elsewhere.get(id));
  here.elsewhere.delete(id);
  here.id = id;
  here.turn += 1;
  rememberSession();
  forgetSession();
  Object.assign(state, { connection: 'connecting', offline: null });
  notices.done = null;
  delay = 1000;
  if (state.view === 'Settings') {
    loadStorage();
    loadNets();
  }
  const { turn } = here;
  reconnect().then(() => {
    if (turn === here.turn && state.view === 'Conversations' && !isTouch.matches) wantFocus('composer');
  });
  draw();
}

// Everything that belongs to one session, except what was written in it.
function forgetSession() {
  Object.assign(state, {
    status: null, transfers: [], overlay: null, menu: null, unlocked: false, storage: null, nets: null,
    drag: { active: false, target: null },
  });
  Object.assign(clips, { query: '', selected: null, found: [], foundFor: '' });
  outbox = [];
  names.machines.clear();
  names.agents.clear();
  noPicture.clear();
  forgetLoads();
  forgetHistory();
  sortThreads();
}
