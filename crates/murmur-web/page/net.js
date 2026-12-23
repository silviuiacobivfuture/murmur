// Talks to the server and holds what it said.

const state = {
  phase: 'loading', // loading, unpaired or ready
  link: 'connecting', // connecting, live or lost
  failure: null, // why the last load failed
  status: null,
  problems: [],
  heard: 0,
  skew: 0,
  tab: 'now',
  sheet: null,
  code: null,
  history: { items: [], loaded: false, stale: false, more: true, loading: false, failure: null },
  busy: new Set(),
  errors: new Map(),
  results: new Map(),
};

const OFFLINE = {
  code: 'page.offline',
  message: 'The computer cannot be reached',
  why: 'This phone or the computer may be off the tailnet, or asleep.',
  fix: 'Check that Tailscale is connected on this phone.',
};

// Resolves to the reply, or throws a failure in the daemon's form.
async function call(path, body) {
  const options = { credentials: 'same-origin', cache: 'no-store' };
  if (AbortSignal.timeout) options.signal = AbortSignal.timeout(25000);
  if (body !== undefined) {
    options.method = 'POST';
    options.headers = { 'Content-Type': 'application/json' };
    options.body = JSON.stringify(body);
  }
  let response;
  let reply = null;
  try {
    response = await fetch(`/api/${path}`, options);
    const text = await response.text();
    if (text) reply = JSON.parse(text);
  } catch {
    throw OFFLINE;
  }
  if (response.ok) return reply;
  if (response.status === 401) unpair();
  throw reply && reply.message ? reply : OFFLINE;
}

function unpair() {
  state.phase = 'unpaired';
  state.status = null;
  state.problems = [];
  state.history = { ...state.history, items: [], loaded: false };
  disconnect();
  if (state.sheet) history.back();
  draw();
}

// Loads run one at a time. A request made during one causes one more.
let loading = false;
let again = false;
async function load() {
  if (loading) {
    again = true;
    return;
  }
  loading = true;
  try {
    const reply = await call('status');
    if (state.status) followRename(state.status, reply.status);
    state.status = reply.status;
    settle();
    state.problems = reply.problems;
    state.skew = reply.now - Date.now();
    state.heard = Date.now();
    state.failure = null;
    state.phase = 'ready';
  } catch (failure) {
    state.failure = failure;
    if (failure === OFFLINE) lost();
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
  state.link = state.link === 'lost' ? 'lost' : 'connecting';
  beat = Date.now();
  source = new EventSource('/api/events');
  source.onmessage = (event) => {
    beat = Date.now();
    if (state.link !== 'live') {
      state.link = 'live';
      delay = 1000;
      load();
      if (state.history.loaded) loadHistory();
    }
    heard(JSON.parse(event.data));
  };
  source.onerror = lost;
}

function disconnect() {
  clearTimeout(retry);
  retry = null;
  if (source) source.close();
  source = null;
}

function lost() {
  if (state.phase === 'unpaired') return;
  if (source) source.close();
  source = null;
  state.link = 'lost';
  draw();
  if (retry) return;
  retry = setTimeout(reconnect, delay);
  delay = Math.min(delay * 2, 15000);
}

// Asks for the status first, because an event stream does not say why it was
// refused.
async function reconnect() {
  clearTimeout(retry);
  retry = null;
  await load();
  if (state.phase !== 'unpaired' && state.failure !== OFFLINE) connect();
}

function heard(update) {
  if (update.activity === 'status_changed') load();
  else if (update.activity === 'history_changed') historyChanged();
  else if (update.activity === 'approval_needed') {
    tell(`New message to approve, from ${author(update)}`);
    load();
  } else if (update.activity === 'problem') load();
  else if (update.activity === 'daemon_lost') {
    state.failure = update;
    draw();
  } else if (update.activity === 'moved') moved(update);
}

function moved(transfer) {
  if (!state.status) return;
  const list = state.status.transfers;
  const place = list.findIndex((other) => other.id === transfer.id);
  if (place >= 0) list[place] = transfer;
  else list.push(transfer);
  draw();
}

// Phones freeze hidden pages without closing their connections, so silence is
// checked as well.
function checkLink() {
  if (document.hidden || state.phase !== 'ready') return;
  if (source && Date.now() - beat > 35000) lost();
}

// Runs one action, and keeps its failure next to the thing it concerns.
async function act(key, path, body, done) {
  if (state.busy.has(key)) return;
  state.busy.add(key);
  state.errors.delete(key);
  draw();
  try {
    done(await call(path, body));
  } catch (failure) {
    state.errors.set(key, failure);
  }
  state.busy.delete(key);
  await load();
  draw();
}

let toastTimer = null;
function tell(text) {
  const toast = placeToast();
  toast.textContent = clean(text);
  toast.className = 'shown';
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    toast.className = '';
    toast.textContent = '';
  }, 5000);
}

// Everything outside an open sheet is hidden from the eye and from screen
// readers, so notices move into it.
function placeToast() {
  const toast = document.getElementById('toast');
  const dialog = document.getElementById('sheet');
  const parent = dialog.open ? dialog : document.body;
  if (toast.parentNode !== parent) parent.append(toast);
  return toast;
}
