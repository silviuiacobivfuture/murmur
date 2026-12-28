// Reads what the agents in the visible panes do. Each agent is read once, however
// many panes show it. Only the pane with the focus waits for news. The others are
// asked one after the other, so six panes need no more connections than one: a
// browser has six for everything, and a machine serves only a few readers.

const BUSY_EVERY = 4000;
const QUIET_EVERY = 15000;
// With a PIN, reading keeps the page unlocked. So it ends after this long
// without the Human, and the page locks as it would by itself.
const UNATTENDED = 10 * MINUTE;

const feeds = new Map();
const watch = { turn: 0, seen: [], poll: null, polled: null, rounds: null };

function feedOf(pane) {
  const key = `${pane.machine} ${pane.agent}`;
  if (!feeds.has(key)) {
    const feed = { ...newWork(), machine: pane.machine, agent: pane.agent, tab: 'work', away: false, due: 0, sign: '', drawn: new Map() };
    feed.atEnd = () => !feed.away;
    feeds.set(key, feed);
  }
  return feeds.get(key);
}

function stopPoll() {
  if (watch.poll) watch.poll.abort();
  Object.assign(watch, { poll: null, polled: null });
}

function forgetFeeds() {
  stopPoll();
  Object.assign(watch, { seen: [], rounds: null, turn: here.turn });
  for (const feed of feeds.values()) feed.tracks = new Map();
  feeds.clear();
}

const isUnattended = () => Boolean(state.status && state.status.pin_set) && Date.now() - ui.used > UNATTENDED;

// Called before every drawing: forgets, starts and stops.
function tendFeeds() {
  if (watch.turn !== here.turn || isLocked()) forgetFeeds();
  if (isUnattended() && !isLocked() && isOnline() && !isPending(() => true)) toggleLock();
  const panes = state.status && !isUnattended() ? visiblePanes().filter((pane) => pane.agent && mayRead(whoIn(pane))) : [];
  watch.seen = [...new Set(panes.map(feedOf))];
  for (const feed of watch.seen) {
    const sign = workSign(workedBy(feed));
    if (feed.sign !== sign) Object.assign(feed, { sign, due: 0 });
  }
  const now = state.status && paneNow();
  const first = now && now.agent && workWait() ? watch.seen.find((feed) => feed === feedOf(now)) : null;
  if (watch.poll && watch.polled !== first) stopPoll();
  if (first && !watch.poll && !isStuck(trackOf(null, first), workedBy(first))) follow(first);
  if (watch.seen.length && !watch.rounds) goRound();
  // What no pane shows is not kept.
  const kept = new Set(panes.length ? space().tabs.flatMap(({ root }) => panesOf(root)).map(({ machine, agent }) => `${machine} ${agent}`) : feeds.keys());
  for (const key of feeds.keys()) if (!kept.has(key)) feeds.delete(key);
}

// Asks once. Whether it worked.
async function askFeed(feed, wait, isWanted, stop) {
  const track = trackOf(null, feed);
  const isNews = Boolean(track.loaded && track.newer);
  try {
    const page = await askWork(track, isNews ? { after: track.newer } : 'newest', isNews ? wait : 0, stop);
    if (!isWanted()) return false;
    absorbWork(track, page, isNews ? 'after' : 'newest');
  } catch (failure) {
    if (!isWanted()) return false;
    failWork(track, failure);
    draw();
    return false;
  }
  return true;
}

async function follow(feed) {
  const poll = new AbortController();
  Object.assign(watch, { poll, polled: feed });
  const isWanted = () => watch.poll === poll;
  // The focus may only be passing by.
  await pause(120);
  while (isWanted()) {
    const track = trackOf(null, feed);
    const { version, loaded } = track;
    const began = Date.now();
    if (!await askFeed(feed, workWait(), isWanted, poll)) {
      if (isWanted()) stopPoll();
      return;
    }
    const isNew = track.version !== version || !loaded;
    if (isNew) draw();
    await pause(!isNew && Date.now() - began < 2000 ? 3000 : 300);
  }
}

// Asks the other panes in turn, and about the subagents that are open in any.
async function goRound() {
  const rounds = {};
  watch.rounds = rounds;
  const isWanted = () => watch.rounds === rounds;
  while (isWanted() && watch.seen.length) {
    const next = watch.seen.filter((feed) => feed.due <= Date.now()).sort((a, b) => a.due - b.due)[0];
    if (next) await visit(next, isWanted);
    await pause(next ? 60 : 400);
  }
  if (isWanted()) watch.rounds = null;
}

async function visit(feed, isWanted) {
  const who = workedBy(feed);
  const found = agentAt(who);
  feed.due = Date.now() + (found && found.agent.status === 'working' ? BUSY_EVERY : QUIET_EVERY);
  if (!found || isStuck(trackOf(null, feed), who)) return;
  const track = trackOf(null, feed);
  const { version, loaded } = track;
  if (feed !== watch.polled && await askFeed(feed, 0, isWanted) && (track.version !== version || !loaded)) draw();
  if (!isWanted()) return;
  const pane = visiblePanes().find((one) => one.agent && feedOf(one) === feed);
  const area = pane && document.getElementById(`feed-${pane.id}`);
  if (area) await refreshSubagents(feed, area);
}

// An answer is read once its agent is on screen.
function noteSeen() {
  if (document.hidden || !isOnline() || !state.status) return;
  const shown = visiblePanes().map(whoIn).filter(Boolean);
  const seen = newAnswers().filter((entry) => entry.session === here.id && !inbox.tried.has(keyOf(entry)) && shown.includes(answererOf(entry)));
  if (seen.length) markRead(seen, false);
}
