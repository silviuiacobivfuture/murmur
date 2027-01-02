// Goes from one room to another. The page shows one at a time. What the
// Human has written stays with its room.

const BUSY = 'Wait until what you asked for is done';
const REMEMBERED = 'murmur-place';
// The daemon's code when this machine is not in the room any more.
const GONE = 'room.unknown';

const here = {
  // The ID of the room that is shown. Every request names it, so nothing the
  // Human does can end up in another one. Null until the computer has said
  // which one it shows by itself.
  id: null,
  // Counts the changes, to recognise answers that come from the room before.
  turn: 0,
  // One that was just joined, to be shown next.
  entered: null,
  // Whether it was created here, so its agents are to be chosen.
  isNew: false,
  // What was written in the rooms that are not shown, by ID.
  elsewhere: new Map(),
  // Whom the Human had open last, in any room: { room, view, who }.
  recent: [],
  // The view that was open when the page was closed, if it was with nobody.
  left: null,
  // An agent to open as soon as the agents of the room are known.
  opening: null,
  // Whether a new agent is wanted in it, as soon as its machines are known.
  starts: false,
};
const MAX_RECENT = 3;

const apiPath = (path, id = here.id) => (id ? `/api/${id}/${path}` : `/api/${path}`);

// What was on screen. Loading the page again in the same tab changes nothing, so
// each tab has its own place and two tabs can show two rooms. A new one starts
// at Home, which offers to continue at the last place.
let noted = '';

// The agent or group that fills the view, or null.
function openedWith() {
  if (state.view === 'Work') return workedBy();
  return state.view === 'Messages' ? talk.selected : null;
}

function noteRecent() {
  const place = { room: here.id, view: state.view, who: openedWith() };
  if (!place.who) return;
  const isOther = ({ room, who }) => room !== place.room || who !== place.who;
  here.recent = [place, ...here.recent.filter(isOther)].slice(0, MAX_RECENT);
}

function rememberPlace() {
  if (!here.id || !state.status) return;
  noteRecent();
  const known = new Set(rooms().map(({ id }) => id));
  const talks = {};
  for (const [id, { selected }] of here.elsewhere) if (selected && known.has(id)) talks[id] = selected;
  if (talk.selected) talks[here.id] = talk.selected;
  const recent = here.recent.filter(({ room }) => known.has(room));
  const place = JSON.stringify({ view: state.view, room: here.id, talks, recent });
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
  forgetLayout();
  forgetTalks();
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
    // Until 0.4 some of the names were others.
    const place = JSON.parse(own || localStorage.getItem(REMEMBERED), inNewWords) || {};
    const isId = (id) => /^[0-9a-f]{32}$/.test(id);
    for (const [id, selected] of Object.entries(place.talks || {})) {
      if (isId(id) && typeof selected === 'string') here.elsewhere.set(id, { ...newTalk(), selected });
    }
    here.recent = recentIn(place).filter(({ room, who }) => isId(room) && typeof who === 'string').slice(0, MAX_RECENT);
    if (isId(place.room)) {
      here.id = place.room;
      Object.assign(talk, here.elsewhere.get(here.id));
      here.elsewhere.delete(here.id);
    }
    const view = viewCalled(place.view);
    if (own && view === 'Work' && here.recent.length) {
      state.view = 'Agents';
      here.opening = here.recent[0].who;
    }
    if (!VIEWS.some(([name]) => name === view) && view !== 'Transfers') return;
    if (own) state.view = view;
    else if (view !== 'Home' && !(view === 'Messages' && talk.selected)) here.left = view;
  } catch {
    // Damaged, or storage is not allowed.
  }
}

// Older versions remembered one conversation of each room, and not their order.
function recentIn({ recent, talks, room }) {
  if (Array.isArray(recent)) return recent.map(({ room: id, view, who }) => ({ room: id, view: view === 'Work' ? view : 'Messages', who }));
  const all = Object.entries(talks || {}).map(([id, who]) => ({ room: id, view: 'Messages', who }));
  return all.sort((a, b) => (b.room === room) - (a.room === room));
}

// What waits for the Human in the rooms that are not shown.
const waitingElsewhere = () => rooms().reduce((sum, { is_shown: shown, waiting }) => sum + (shown ? 0 : waiting), 0);

// Why the page has to stay with its room now. An answer would otherwise
// arrive in the wrong one, unless what was asked for names its room.
const mustStay = () => (isPending(({ room }) => !room) ? BUSY : null);

// Whether this room's PIN protects the page as well.
const isHome = () => !rooms().length || rooms()[0].is_shown;

function switchRoom(id) {
  if (!mustStay() && here.id !== id) showRoom(id);
}

// Shows a room that was just joined, and what became of joining it.
function showEntered() {
  if (!here.entered || mustStay()) return;
  const { done } = notices;
  switchRoom(here.entered);
  here.entered = null;
  notices.done = done;
  // What the room still needs is in the Inbox.
  openView('Home');
  if (!here.isNew) return;
  here.isNew = false;
  withScript(lazy, ({ membersEdit }) => openOverlay(membersEdit()));
}

// Learns which room the computer shows if none was chosen.
function noteRoom(status) {
  const shown = shownIn(status);
  if (!shown || here.id === shown.id) return;
  here.id = shown.id;
  Object.assign(talk, here.elsewhere.get(shown.id));
  here.elsewhere.delete(shown.id);
}

// The computer does not know the shown room any more, so this goes to the
// usual one.
function roomGone(failure) {
  const lost = [...pending].filter(([, { room }]) => !room || room === here.id);
  for (const [id] of lost) pending.delete(id);
  // Saving a file tells its own result.
  for (const [, action] of lost) if (action.kind !== 'save') refused(action, failure);
  // It ended while the page was closed, so nothing on screen changes.
  if (!state.status) {
    showRoom(null);
    return;
  }
  const name = state.status.room || 'The room';
  showRoom(null);
  addProblem(`${name} is not on this machine any more`, {
    code: failure.code,
    message: 'the page shows another room now',
    why: 'this machine left that room or was removed from it',
    fix: 'to come back, join it again or ask its owner for an invitation',
  });
}

// The Human took this machine out of the room that was shown.
function leftRoom() {
  const { done } = notices;
  showRoom(null);
  openView('Rooms');
  notices.done = done;
}

function showRoom(id) {
  disconnect();
  if (here.id) here.elsewhere.set(here.id, { ...talk });
  Object.assign(talk, newTalk(), here.elsewhere.get(id));
  here.elsewhere.delete(id);
  here.id = id;
  here.turn += 1;
  forgetRoom();
  Object.assign(state, { connection: 'connecting', offline: null });
  notices.done = null;
  delay = 1000;
  loadFor(state.view);
  const { turn } = here;
  reconnect().then(() => {
    if (turn === here.turn && state.view === 'Messages' && mayFocus()) wantFocus('composer');
  });
  draw();
}

// The view of the clipboard, see `chat/clipboard.js`.
const clips = { query: '', selected: null, found: [], foundFor: '' };

// Everything that belongs to one room, except what was written in it.
function forgetRoom() {
  Object.assign(state, {
    status: null, opened: false, templates: null, transfers: [], overlay: null, menu: null, undo: null, unlocked: false, storage: null, nets: null,
    drag: { active: false, target: null },
  });
  Object.assign(clips, { query: '', selected: null, found: [], foundFor: '' });
  outbox = [];
  verdicts.clear();
  edits.clear();
  Object.assign(here, { opening: null, starts: false });
  names.machines.clear();
  names.agents.clear();
  noPicture.clear();
  forgetLoads();
  forgetHistory();
  sortThreads();
}
