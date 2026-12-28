// Goes from one session to another. The page shows one at a time. What the
// Human has written stays with its session.

const BUSY = 'Wait until what you asked for is done';
const REMEMBERED = 'murmur-place';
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
  // Whom the Human had open last, in any session: { session, view, who }.
  recent: [],
  // The view that was open when the page was closed, if it was with nobody.
  left: null,
  // An agent to open as soon as the agents of the session are known.
  opening: null,
};
const MAX_RECENT = 3;

// Pairing is for the whole page.
const apiPath = (path, id = here.id) => (id && path !== 'pair' ? `/api/${id}/${path}` : `/api/${path}`);

// What was on screen. Loading the page again in the same tab changes nothing, so
// each tab has its own place and two tabs can show two sessions. A new one starts
// at Home, which offers to continue at the last place.
let noted = '';

// The agent or team that fills the view, or null.
function openedWith() {
  if (state.view === 'Work') return typeof workedBy === 'function' ? workedBy() : null;
  return state.view === 'Messages' ? talk.selected : null;
}

function noteRecent() {
  const place = { session: here.id, view: state.view, who: openedWith() };
  if (!place.who) return;
  const isOther = ({ session, who }) => session !== place.session || who !== place.who;
  here.recent = [place, ...here.recent.filter(isOther)].slice(0, MAX_RECENT);
}

function rememberPlace() {
  if (!here.id || !state.status) return;
  noteRecent();
  const known = new Set(sessions().map(({ id }) => id));
  const talks = {};
  for (const [id, { selected }] of here.elsewhere) if (selected && known.has(id)) talks[id] = selected;
  if (talk.selected) talks[here.id] = talk.selected;
  const recent = here.recent.filter(({ session }) => known.has(session));
  const place = JSON.stringify({ view: state.view, session: here.id, talks, recent });
  if (place === noted) return;
  noted = place;
  try {
    sessionStorage.setItem(REMEMBERED, place);
    localStorage.setItem(REMEMBERED, place);
  } catch {
    // It still applies until the page is closed.
  }
}

function forgetPlace() {
  noted = '';
  Object.assign(here, { recent: [], left: null });
  try {
    sessionStorage.removeItem(REMEMBERED);
    localStorage.removeItem(REMEMBERED);
  } catch {
    // Then nothing was kept either.
  }
}

function recallPlace() {
  try {
    const own = sessionStorage.getItem(REMEMBERED);
    const place = JSON.parse(own || localStorage.getItem(REMEMBERED)) || {};
    const isId = (id) => /^[0-9a-f]{32}$/.test(id);
    for (const [id, selected] of Object.entries(place.talks || {})) {
      if (isId(id) && typeof selected === 'string') here.elsewhere.set(id, { ...newTalk(), selected });
    }
    here.recent = recentIn(place).filter(({ session, who }) => isId(session) && typeof who === 'string').slice(0, MAX_RECENT);
    if (isId(place.session)) {
      here.id = place.session;
      Object.assign(talk, here.elsewhere.get(here.id));
      here.elsewhere.delete(here.id);
    }
    const view = viewCalled(place.view);
    if (own && view === 'Work' && here.recent.length) {
      state.view = 'Agents';
      here.opening = here.recent[0].who;
    }
    if (!VIEWS.some(([name]) => name === view)) return;
    if (own) state.view = view;
    else if (view !== 'Home' && !(view === 'Messages' && talk.selected)) here.left = view;
  } catch {
    // Damaged, or storage is not allowed.
  }
}

// Older versions remembered one conversation of each session, and not their order.
function recentIn({ recent, talks, session }) {
  if (Array.isArray(recent)) return recent.map(({ session: id, view, who }) => ({ session: id, view: view === 'Work' ? view : 'Messages', who }));
  const all = Object.entries(talks || {}).map(([id, who]) => ({ session: id, view: 'Messages', who }));
  return all.sort((a, b) => (b.session === session) - (a.session === session));
}

// What waits for the Human in the sessions that are not shown.
const waitingElsewhere = () => sessions().reduce((sum, { is_shown: shown, waiting }) => sum + (shown ? 0 : waiting), 0);

// Why the page has to stay with its session now. An answer would otherwise
// arrive in the wrong one, unless what was asked for names its session.
const mustStay = () => (isPending(({ session }) => !session) ? BUSY : null);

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
}

// The computer does not know the shown session any more, so this goes to the
// usual one.
function sessionGone(failure) {
  const lost = [...pending].filter(([, { session }]) => !session || session === here.id);
  for (const [id] of lost) pending.delete(id);
  // Saving a file tells its own result.
  for (const [, action] of lost) if (action.kind !== 'save') refused(action, failure);
  // It ended while the page was closed, so nothing on screen changes.
  if (!state.status) {
    showSession(null);
    return;
  }
  const name = state.status.session || 'The session';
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
    if (turn === here.turn && state.view === 'Messages' && !isTouch.matches) wantFocus('composer');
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
  here.opening = null;
  names.machines.clear();
  names.agents.clear();
  noPicture.clear();
  forgetLoads();
  forgetHistory();
  sortThreads();
}
