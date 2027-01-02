// What the screen knows of the log: the records of all own machines in one list, and how
// the machines are. It is forgotten when the screen is left.

const PAGE_OF_LOG = 100;
const FOLLOW = 5000;
const LOOK = 10000;
// Two machines never tell at the same moment.
const OVERLAP = 60000;
const AROUND = 30000;
const WRONG = 'login.password';

// Only this open page has it, so another page of the same phone asks for the password.
const newSecret = () => [...crypto.getRandomValues(new Uint8Array(24))].map((byte) => byte.toString(16).padStart(2, '0')).join('');
const freshRecords = () => ({ known: new Map(), machines: [], horizon: 0, isEnd: false, isLoaded: false, busy: null, failure: null, held: new Map(), chosen: null });

const logs = {
  tab: 'events', turn: 0, screen: null, isOpen: false, isOpening: false, password: '', failure: null, load: 0, asked: 0, isFollowing: false,
  filter: { machine: '', part: '', level: 'info', time: 'day', text: '' },
  list: freshRecords(), around: null, typing: null, names: new Set(),
  look: null, lookFailure: null, looked: 0, isLooking: false, day: false,
};
const listNow = () => (logs.around ? logs.around.list : logs.list);

const askLog = (ask, body = {}) => call('asks/log', { ask, ...body });

// Who leaves the screen has to type the password again.
function leave() {
  if (logs.isOpen) askLog('close', { screen: logs.screen }).catch(() => {});
  clearTimeout(logs.typing);
  Object.assign(logs, { screen: null, isOpen: false, isOpening: false, password: '', failure: null, load: logs.load + 1, list: freshRecords(), around: null, look: null, lookFailure: null, looked: 0, isLooking: false, isFollowing: false });
}

// Opens the log for this page.
async function openRecords() {
  const { password } = logs;
  const load = logs.load + 1;
  const screen = newSecret();
  Object.assign(logs, { password: '', failure: null, isOpening: true, load, screen });
  draw();
  try {
    await askLog('open', { password, screen });
    if (load !== logs.load) return;
    Object.assign(logs, { isOpen: true, isOpening: false });
    readNewest();
  } catch (failure) {
    if (load !== logs.load) return;
    Object.assign(logs, { failure, isOpening: false });
    wantFocus('log-password');
  }
  draw();
}

// It was open too long, or the daemon started again.
function shutRecords(failure) {
  Object.assign(logs, { isOpen: false, screen: null, failure: { ...failure, isOver: true }, load: logs.load + 1, list: freshRecords(), around: null, isFollowing: false });
  wantFocus('log-password');
}

// Which records are wanted now, without their time.
function wantedNow() {
  if (logs.around) return { machines: [], wanted: { level: 'detail', limit: PAGE_OF_LOG } };
  const { machine, part, level, text } = logs.filter;
  return { machines: machine ? [machine] : [], wanted: { level, limit: PAGE_OF_LOG, ...(part && { parts: [part] }), ...(text.trim() && { text: text.trim() }) } };
}

function sinceNow() {
  if (logs.around) return logs.around.at - AROUND;
  const [, , , time] = TIMES.find(([name]) => name === logs.filter.time);
  return time ? Math.max(0, Math.round(now() - time)) : 0;
}

// The records of one answer by the clock of this computer. One that came again counts more.
function takeRecords(into, answer) {
  for (const { machine, records, ahead } of answer) {
    for (const record of records) {
      const key = `${machine} ${record.number} ${record.number ? '' : record.at}`;
      into.set(key, { key, machine, record, at: record.at - (ahead || 0) });
    }
  }
}

// How far back nothing is missing: a machine that gave a full page has more before its
// oldest record. What others told from before that waits until it is known.
function horizonOf(answer) {
  const full = answer.filter(({ records }) => records.length >= PAGE_OF_LOG);
  return full.length ? Math.max(...full.map(({ records, ahead }) => records[0].at - (ahead || 0))) : 0;
}

const newestFirst = (one, other) => other.at - one.at || (one.machine === other.machine ? other.record.number - one.record.number : one.machine < other.machine ? -1 : 1);
const shownRecords = (list) => [...list.known.values()].filter(({ at }) => at >= list.horizon).sort(newestFirst);

async function readPage(list, kind, until) {
  const load = kind === 'first' ? logs.load += 1 : logs.load;
  const { machines, wanted } = wantedNow();
  const since = sinceNow();
  Object.assign(list, { busy: kind, failure: null });
  logs.asked = Date.now();
  draw();
  try {
    const answer = await askLog('read', { screen: logs.screen, machines, wanted: { ...wanted, ...(since && { since }), ...(until && { until }) } });
    if (load !== logs.load) return;
    takeRecords(list.known, answer.machines);
    const horizon = horizonOf(answer.machines);
    // Very many in one moment: go on before it, or this would never end.
    Object.assign(list, { horizon: until && horizon >= until ? until - 1 : horizon, isEnd: !horizon, isLoaded: true, machines: answer.machines.map(({ machine, why }) => ({ machine, why })) });
  } catch (failure) {
    if (load !== logs.load) return;
    if (failure.code === WRONG) shutRecords(failure);
    else list.failure = failure;
  }
  list.busy = null;
  draw();
}

// From the start, with the filters of now.
function readNewest() {
  if (!logs.isOpen) return;
  const fresh = freshRecords();
  if (logs.around) logs.around.list = fresh;
  else logs.list = fresh;
  readPage(fresh, 'first', logs.around ? logs.around.at + AROUND : null);
}

function readOlder() {
  const list = listNow();
  if (logs.isOpen && list.isLoaded && !list.isEnd && !list.busy && !list.failure) readPage(list, 'older', list.horizon);
}

function setFilter(name, value) {
  logs.filter[name] = value;
  clearTimeout(logs.typing);
  // Each letter would be a question to every machine.
  if (name === 'text') logs.typing = setTimeout(readNewest, 400);
  else readNewest();
  draw();
}

// What all machines did at that moment. The list of before stays as it was.
function showAround(entry) {
  logs.around = { at: entry.at, key: entry.key, list: null };
  readNewest();
}
function leaveAround() {
  const { key } = logs.around;
  logs.around = null;
  logs.load += 1;
  logs.list.busy = null;
  wantFocus(`event-${key}`);
}

// New ones are held while somebody reads, so that nothing moves under the finger.
const isReading = () => Boolean(listNow().chosen) || ((document.getElementById('scroll-log') || {}).scrollTop || 0) > 8;
function showHeld() {
  const { list } = logs;
  for (const [key, entry] of list.held) list.known.set(key, entry);
  list.held.clear();
  list.chosen = null;
  const box = document.getElementById('scroll-log');
  if (box) box.scrollTop = 0;
  draw();
}

async function followRecords() {
  const { list, load } = logs;
  const since = Math.round(now() - (Date.now() - logs.asked) - OVERLAP);
  Object.assign(logs, { isFollowing: true, asked: Date.now() });
  const { machines, wanted } = wantedNow();
  try {
    const answer = await askLog('read', { screen: logs.screen, machines, follow: true, wanted: { ...wanted, since: Math.max(1, since, sinceNow()) } });
    if (load === logs.load && list === logs.list) takeNews(list, answer.machines);
  } catch (failure) {
    if (load === logs.load && failure.code === WRONG) shutRecords(failure);
    // Without an answer the line at the top says that the page is offline.
  }
  logs.isFollowing = false;
  draw();
}

function takeNews(list, answer) {
  const isBack = list.machines.some(({ machine, why }) => why && answer.some((one) => one.machine === machine && !one.why));
  // More than one page came meanwhile, or a machine is here again with all that it did.
  if ((isBack || horizonOf(answer)) && !isReading()) {
    readNewest();
    return;
  }
  // While somebody reads, what came after a gap is not put in as if nothing was missing.
  if (!isBack) list.machines = answer.map(({ machine, why }) => ({ machine, why }));
  if (horizonOf(answer)) {
    list.isBehind = true;
    return;
  }
  const came = new Map();
  takeRecords(came, answer);
  const isHeld = isReading();
  for (const [key, entry] of came) {
    if (list.known.has(key) || !isHeld) list.known.set(key, entry);
    else list.held.set(key, entry);
  }
}

async function readLook() {
  const { day, load } = logs;
  Object.assign(logs, { isLooking: true, looked: Date.now() });
  try {
    const answer = await askLog('look', { day });
    if (load === logs.load && day === logs.day) Object.assign(logs, { look: answer, lookFailure: null });
  } catch (failure) {
    if (load === logs.load) logs.lookFailure = failure;
  }
  if (load === logs.load) logs.isLooking = false;
  draw();
}

// After each drawing, and each few seconds.
function tendLog() {
  if (state.view !== 'Log' || document.hidden || !isOnline()) return;
  if (logs.turn !== here.turn) {
    leave();
    logs.turn = here.turn;
  }
  if (logs.tab !== 'events') {
    const isOver = Date.now() - logs.looked > LOOK;
    const isStuck = logs.lookFailure && isPinMissing(logs.lookFailure) && isLocked();
    if (!logs.isLooking && !isStuck && (isOver || !(logs.look || logs.lookFailure))) readLook();
  } else if (logs.isOpen && !logs.around && logs.list.isLoaded && !logs.list.busy && !logs.isFollowing && Date.now() - logs.asked > FOLLOW) followRecords();
}
