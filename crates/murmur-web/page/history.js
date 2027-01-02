// The part of the shared history that is loaded, kept in order and complete
// from the newest item down to the oldest loaded one.

const PAGE = 200;
// Asked for when something has changed. Usually that is one item.
const NEWS = 20;
// Bounds memory use.
const MAX_ITEMS = 10000;
// Pages read again to update messages that are still on their way.
const REFRESH_PAGES = 4;
const FINAL = ['delivered', 'rejected', 'expired'];

const log = {
  items: new Map(),
  // Newest last. Rebuilt when something was added.
  sorted: [],
  version: 0,
  loaded: false,
  complete: false,
  loading: false,
  stale: false,
  // Whether the names in the loaded part are out of date.
  renamed: false,
  failure: null,
  gap: null,
  unsettled: null,
  refreshes: 0,
};

const earlier = (a, b) => a.millis - b.millis || a.counter - b.counter;
const timeOf = (time) => `${time.millis}.${time.counter}`;
const hasOlder = () => log.loaded && !log.complete && log.items.size < MAX_ITEMS;

function forgetHistory() {
  Object.assign(log, {
    items: new Map(), sorted: [], loaded: false, complete: false, failure: null,
    loading: false, stale: false, renamed: false, gap: null, unsettled: null, refreshes: 0,
  });
  fetching.clear();
  log.version += 1;
}

// Adds a page. Returns where the next page must start if there would otherwise
// be a gap.
function absorb(before, page, limit) {
  if (!before) {
    log.gap = log.sorted.length ? log.sorted.at(-1).timestamp : null;
    const open = log.sorted.find((item) => item.state && !FINAL.includes(item.state));
    log.unsettled = open ? open.timestamp : null;
    log.refreshes = REFRESH_PAGES;
  }
  log.loaded = true;
  log.failure = null;
  let changed = false;
  for (const item of page) changed = keep(item) || changed;
  if (changed) {
    log.sorted = [...log.items.values()].sort((a, b) =>
      earlier(a.timestamp, b.timestamp) || (a.key < b.key ? -1 : 1));
    log.version += 1;
  }
  if (page.length < limit) {
    log.complete = true;
    return null;
  }
  const oldest = page.at(-1).timestamp;
  const missing = log.gap && earlier(oldest, log.gap) > 0;
  const refresh = log.refreshes > 0 && log.unsettled && earlier(oldest, log.unsettled) > 0;
  if (refresh && !missing) log.refreshes -= 1;
  // The same start again would never end.
  const same = before && earlier(before, oldest) === 0;
  return !same && (missing || refresh) ? oldest : null;
}

function keep(item) {
  item.key = idOf(item.id);
  const known = log.items.get(item.key);
  // Only the state of an entry ever changes, and its machine's name.
  if (known && known.state === item.state && known.taken_back === item.taken_back && known.machine === item.machine) return false;
  if (known && known.cut !== item.cut) Object.assign(item, { event: known.event, cut: known.cut });
  log.items.set(item.key, item);
  return true;
}

async function loadHistory(before) {
  if (log.loading) {
    if (!before) log.stale = true;
    return;
  }
  log.loading = true;
  let start = before || null;
  try {
    do {
      log.stale = log.stale && Boolean(start);
      const limit = start || !log.loaded || log.renamed ? PAGE : NEWS;
      log.renamed = false;
      const page = await call(`history?limit=${limit}${start ? `&before=${timeOf(start)}` : ''}`);
      start = absorb(start, page, limit);
      sortThreads();
      draw();
    } while (start);
  } catch (failure) {
    log.failure = failure;
  }
  log.loading = false;
  draw();
  if (log.stale) setTimeout(loadHistory, 40);
}

function loadOlder() {
  // After an error it is up to the Human to try again.
  if (log.loading || log.failure || !isOnline() || !hasOlder()) return;
  loadHistory(log.sorted[0].timestamp);
}

// Long texts arrive cut. This gets the rest of one, once.
const fetching = new Map();
// Whoever asks while it comes waits for the same answer.
function loadWhole(key) {
  const item = log.items.get(key);
  if (!item || !item.cut) return Promise.resolve();
  if (!fetching.has(key)) fetching.set(key, fetchWhole(key));
  return fetching.get(key);
}
async function fetchWhole(key) {
  const item = log.items.get(key);
  try {
    const whole = await call(`item?id=${key}&at=${timeOf(item.timestamp)}`);
    const known = log.items.get(key);
    if (known) {
      log.items.set(key, { ...known, event: whole.event, cut: false });
      log.sorted = log.sorted.map((other) => (other.key === key ? log.items.get(key) : other));
      log.version += 1;
      sortThreads();
    }
  } catch (failure) {
    addProblem('The rest of the text was not loaded', failure);
    log.items.get(key).broken = true;
  }
  fetching.delete(key);
  draw();
}
