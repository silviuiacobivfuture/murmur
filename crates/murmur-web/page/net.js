// Talks to the server: single requests, and the stream of events.

const OFFLINE = {
  code: 'page.offline',
  message: 'the computer cannot be reached',
  why: 'this device or the computer may be off the tailnet, or asleep',
  fix: 'check that Tailscale is connected on this device and that the computer is on',
};

const TURNED_OFF = {
  code: 'page.off',
  message: 'the web page was turned off',
  why: 'it was turned off from this page',
  fix: 'turn it on in murmur on the computer, or run `murmur web enable` there',
};

// The formats keep some names from before 0.4.0. They become the new ones here,
// wherever something is read.
const NEW_NAMES = { session: 'room', sessions: 'rooms', session_name: 'room_name', orchestrator: 'lead' };

// For `JSON.parse`, which calls it for each value.
function inNewWords(_, value) {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return value;
  for (const [old, now] of Object.entries(NEW_NAMES)) {
    if (!Object.hasOwn(value, old)) continue;
    value[now] = value[old];
    delete value[old];
  }
  return value;
}

// Resolves to the reply, or throws a failure in the daemon's form. If the page
// shows another room by then, it does neither: nobody waits for it any more.
// A request that names its room is always answered, whichever one is shown.
// An empty name is for what does not depend on the room.
// `stop` is for one that can be ended before, and then replaces the patience.
async function call(path, body, patience = 25000, room = null, stop = null) {
  const { turn } = here;
  const id = room ?? here.id;
  const isLate = () => room === null && turn !== here.turn;
  const options = { credentials: 'same-origin', cache: 'no-store' };
  if (stop) options.signal = stop.signal;
  else if (AbortSignal.timeout) options.signal = AbortSignal.timeout(patience);
  if (body !== undefined) {
    options.method = 'POST';
    options.headers = { 'Content-Type': 'application/json' };
    options.body = JSON.stringify(body);
  }
  let response;
  let reply = null;
  try {
    response = await fetch(apiPath(path, id), options);
    const text = await response.text();
    if (text) reply = JSON.parse(text, inNewWords);
  } catch {
    if (isLate()) return never();
    throw OFFLINE;
  }
  // Not yet for these two: the page may have to say what became of them.
  if (path !== 'signin' && path !== 'enter') checkVersion(response);
  if (response.status === 401) signOut();
  if (isLate()) return never();
  if (id && id === here.id && reply && reply.code === GONE) {
    roomGone(reply);
    return never();
  }
  if (response.ok) return reply;
  throw reply && reply.message ? reply : OFFLINE;
}

const SIGNED_OUT = {
  code: 'web.signed_out', message: 'this device was signed out',
  why: 'somebody ended it, or it was not used for 30 days', fix: 'sign in again with the password of murmur',
};

const never = () => new Promise(() => {});

// Nothing of the rooms stays on a device that has no access any more.
function signOut() {
  disconnect();
  if (state.status) welcome.failure = SIGNED_OUT;
  state.phase = 'outside';
  Object.assign(notices, { done: null, problems: [] });
  Object.assign(talk, newTalk());
  unaddressed.draft = null;
  Object.assign(here, { id: null, entered: null });
  here.elsewhere.clear();
  forgetPlace();
  forgetPlaces();
  forgetInbox();
  Object.assign(shares, newShares());
  forgetRoom();
  draw();
}

// Loads run one at a time. A request made during one causes one more.
let loading = false;
let again = false;
function forgetLoads() {
  loading = false;
  again = false;
}

async function load() {
  if (loading) {
    again = true;
    return;
  }
  loading = true;
  try {
    const silent = setTimeout(seek, SILENT_AFTER);
    const status = await call('status').finally(() => clearTimeout(silent));
    applyStatus(status);
    openWaited();
    loadInbox();
    loadShares();
    state.phase = 'ready';
    state.connection = 'online';
    state.offline = null;
    tendPlaces();
    tellArrival();
    // Not needed for the first look, but to say that somebody is here.
    if (!soundScript.made) loadScript(soundScript);
  } catch (failure) {
    if (state.phase !== 'outside') {
      state.connection = 'offline';
      state.offline = failure;
      if (failure === OFFLINE || failure.code === MOVED) lost();
      if (failure.code === MOVED) follow(failure);
      else if (failure !== OFFLINE) places.moved = null;
    }
  }
  loading = false;
  draw();
  if (again && state.phase === 'ready') {
    again = false;
    setTimeout(load, 200);
  }
}

let source = null;
let beat = 0;
let retry = null;
let delay = 1000;

function connect() {
  disconnect();
  beat = Date.now();
  let first = true;
  const stream = new EventSource(apiPath('events'));
  source = stream;
  stream.onmessage = (event) => {
    if (stream !== source) return;
    beat = Date.now();
    if (first) {
      first = false;
      state.turnedOff = false;
      delay = 1000;
      load();
      loadHistory();
    }
    heard(JSON.parse(event.data, inNewWords));
  };
  stream.onerror = () => { if (stream === source) lost(); };
}

function disconnect() {
  clearTimeout(retry);
  retry = null;
  if (source) source.close();
  source = null;
}

function lost() {
  if (state.phase === 'outside') return;
  if (source) source.close();
  source = null;
  state.connection = 'offline';
  state.offline = state.offline || OFFLINE;
  draw();
  seek();
  if (retry) return;
  retry = setTimeout(reconnect, delay);
  // Another machine takes over within seconds.
  delay = Math.min(delay * 2, places.list.length ? 4000 : 15000);
}

// Asks for the status first, because an event stream does not say why it was
// refused.
async function reconnect() {
  clearTimeout(retry);
  retry = null;
  await arrive();
  await load();
  if (state.phase !== 'outside' && state.offline !== OFFLINE && !places.moved) connect();
}

function retryNow() {
  delay = 1000;
  // After an error it is up to the Human to load the history again.
  log.failure = null;
  if (state.phase !== 'outside') reconnect();
}

function heard(update) {
  switch (update.activity) {
    case 'status_changed':
    case 'problem':
      load();
      break;
    case 'history_changed':
      loadHistory();
      // It may be an answer.
      loadInbox();
      if (state.view === 'Router') lazy.made?.loadRouterTalk();
      break;
    case 'approval_needed':
      say('A message needs your approval');
      load();
      break;
    case 'sound':
      soundScript.made?.heardSound(update);
      break;
    case 'moved':
      moved(update);
      draw();
      break;
    case 'daemon_lost':
      if (update.code === GONE && here.id) {
        roomGone(update);
        break;
      }
      state.connection = 'offline';
      state.offline = update;
      draw();
      break;
    default:
  }
}

// Phones freeze hidden pages without closing their connections, so silence is
// checked as well.
function checkLink() {
  if (document.hidden || state.phase !== 'ready') return;
  if (source && Date.now() - beat > 35000) lost();
  // The daemon may have come back while nothing else changed.
  else if (source && state.connection === 'offline') load();
}
