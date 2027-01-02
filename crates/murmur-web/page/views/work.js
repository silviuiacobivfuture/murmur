// What an agent did, newest at the end, with everything to open.
//
// Nothing of it is stored on this device. It is read while somebody looks, and
// forgotten when the page is locked or shows another room. What draws it is in
// `work-track.js`, which is loaded once somebody looks.

const WORK_WAIT = 20000;
// Lines that are added each time the start is reached.
const WORK_STEP = 60;
// More entries than this are dropped at the start, to bound memory use.
const MAX_WORK = 4000;
// Problems that do not go away by asking again.
const LASTING = ['work.pin_needed', 'work.outdated', 'work.missing', 'work.away', 'agent.unknown', LOCKED];

// A transcript, with an ID that of a subagent. It belongs to `of`: `work` or a pane.
const newTrack = (id, of) => ({
  id, of, entries: new Map(), groups: new Map(), version: 0, built: -1, blocks: [],
  loaded: false, busy: false, missing: false, failure: null, older: null, newer: null, skipped: 0,
});

const newTalks = () => ({
  items: new Map(), entries: [], loaded: false, complete: false, loading: false, failure: null, until: 0,
  // The state of the history that this belongs to.
  seen: null, filter: 'all',
});

const entryKey = (entry) => `${entry.cursor} ${entry.block}`;

const newWork = () => ({
  tracks: new Map(),
  // What is open, by its place.
  opened: new Set(),
  shown: WORK_STEP,
  // Entries that came while the Human was reading further up.
  fresh: 0,
  // Something was just opened, so what was pressed must stay where it is.
  held: false,
  subagent: null,
  atEnd: isAtEnd,
  talks: newTalks(),
});
const work = { ...newWork(), machine: null, agent: null, tab: 'work', turn: 0, poll: null };
// `subagent` is the one that is open, by its ID.

function openWork(who, wanted = null, subagent = null) {
  const found = agentAt(who);
  const machine = hex(found.machine.id);
  const tab = wanted || (found.machine.is_foreign ? 'with' : 'work');
  if (work.machine !== machine || work.agent !== found.agent.name) {
    forgetWork();
    Object.assign(work, { machine, agent: found.agent.name, tab, turn: here.turn, subagent: null });
  } else if (wanted) work.tab = wanted;
  // One that was opened from elsewhere leads back there.
  Object.assign(work, { direct: Boolean(subagent) }, subagent && { subagent, shown: WORK_STEP });
  openView('Work');
}

function forgetWork() {
  stopWork();
  Object.assign(work, newWork(), { subagent: work.subagent });
}

function stopWork(of = work) {
  if (of.poll) of.poll.abort();
  of.poll = null;
}

// The agent that is shown, also after it got another name.
const workedBy = (of = work) => of.agent && currentAddress(of.machine, {
  agent: of.agent, machine: (machineById(of.machine) || { name: 'gone' }).name,
});

function trackOf(id, of = work) {
  if (!of.tracks.has(id)) of.tracks.set(id, newTrack(id, of));
  return of.tracks.get(id);
}

function toggleWork(at, of) {
  if (!of.opened.delete(at)) of.opened.add(at);
  of.held = true;
  if (of.inChat) holdChat();
  draw();
}

// What could change whether the work can be read.
function workSign(who) {
  const found = agentAt(who);
  return JSON.stringify([state.status.pin_set, found && [found.machine.online, found.agent.status, found.machine.facts && found.machine.facts.version]]);
}

const mayRead = (who) => {
  const found = agentAt(who);
  return Boolean(found) && !found.machine.is_foreign && !isLocked() && isOnline() && !document.hidden;
};

function isStuck({ failure }, who) {
  if (!failure) return false;
  return LASTING.includes(failure.code) ? failure.sign === workSign(who) : Date.now() < failure.until;
}

// Called before every drawing: forgets, starts and stops.
function tendWork() {
  workScript.made?.tendChat();
  if (work.turn !== here.turn || state.phase === 'outside') {
    if (work.agent) forgetWork();
    Object.assign(work, { subagent: null, machine: null, agent: null, turn: here.turn });
    if (state.view === 'Work') state.view = 'Agents';
    return;
  }
  if (!work.agent) {
    if (state.view === 'Work') state.view = 'Agents';
    return;
  }
  if (isLocked() && (work.tracks.size || work.poll)) forgetWork();
  const isSeen = state.view === 'Work' && state.phase === 'ready' && state.status && !isUnattended();
  if (!isSeen || !mayRead(workedBy())) stopWork();
  else if (!work.poll && !isStuck(trackOf(null), workedBy())) followWork();
  if (isSeen) workScript.made?.refreshTalks();
}

const askWork = (track, at, wait = 0, stop = null) => call('work', {
  agent: address(workedBy(track.of)), subagent: track.id, at, wait_ms: wait,
}, 45000, null, stop);

// With a PIN, another room than the first has one connection for everything.
// Waiting there would hold up all else.
const workWait = () => (isHome() || !state.status.pin_set ? WORK_WAIT : 0);

const pause = (millis) => new Promise((ok) => { setTimeout(ok, millis); });

// Asks for news, one question after the other, until the view is left. A request
// that nobody waits for is ended, since browsers allow only a few at once.
async function followWork(of = work) {
  const poll = new AbortController();
  of.poll = poll;
  const track = trackOf(null, of);
  while (of.poll === poll) {
    const began = Date.now();
    const count = track.version;
    const isNews = track.loaded && track.newer;
    try {
      const page = await askWork(track, isNews ? { after: track.newer } : 'newest', isNews ? workWait() : 0, poll);
      if (of.poll !== poll) return;
      absorbWork(track, page, isNews ? 'after' : 'newest');
    } catch (failure) {
      if (of.poll !== poll) return;
      failWork(track, failure);
      of.poll = null;
      draw();
      return;
    }
    draw();
    if (track.version === count && Date.now() - began < 2000) await pause(3000);
    else await pause(300);
  }
}

function failWork(track, failure) {
  if (failure.code === LOCKED) state.unlocked = false;
  track.failure = { ...failure, sign: workSign(workedBy(track.of)), until: Date.now() + 8000 };
}

function absorbWork(track, page, where) {
  const { of } = track;
  track.failure = null;
  if (page.state === 'changed') {
    // It was replaced, so everything is read again.
    const { id } = track;
    Object.assign(track, newTrack(id, of), { version: track.version + 1 });
    return;
  }
  track.missing = page.state === 'missing' && !track.entries.size;
  track.loaded = true;
  if (page.state === 'missing') return;
  track.skipped += page.skipped;
  if (where !== 'after') track.older = page.older;
  if (where !== 'before') track.newer = page.newer || track.newer;
  if (!page.entries.length) return;
  const known = [...track.entries];
  const fresh = page.entries.map((entry) => [entryKey(entry), entry]).filter(([key]) => !track.entries.has(key));
  track.entries = new Map(where === 'before' ? [...fresh, ...known] : [...known, ...fresh]);
  track.version += 1;
  if (where === 'after' && !of.atEnd()) {
    if (!track.id && of.tab === 'work') of.fresh += fresh.filter(([, entry]) => entry.kind !== 'result').length;
    // Otherwise what is being read would leave the page at the top.
    of.shown += fresh.length;
  } else if (where === 'after' && track.entries.size > MAX_WORK) dropOldest(track);
}

function dropOldest(track) {
  const all = [...track.entries];
  let start = all.length - MAX_WORK * 0.75;
  // A cursor is for a whole line.
  while (start > 0 && all[start - 1][1].cursor === all[start][1].cursor) start -= 1;
  track.entries = new Map(all.slice(start));
  track.older = all[start][1].cursor;
}

// Loads the start of a transcript, or what came before. A page can be empty
// although there is more, since a machine reads only so much at once.
async function loadWork(track) {
  const { of } = track;
  if (track.busy || !mayRead(workedBy(of)) || (track.loaded && !track.older)) return;
  const { tracks } = of;
  const isWanted = () => of.tracks === tracks && mayRead(workedBy(of));
  track.busy = true;
  const count = track.version;
  try {
    do {
      const isFirst = !track.loaded;
      const page = await askWork(track, isFirst ? 'newest' : { before: track.older });
      if (of.tracks !== tracks) return;
      absorbWork(track, page, isFirst ? 'newest' : 'before');
    } while (track.version === count && track.older && isWanted());
  } catch (failure) {
    if (of.tracks !== tracks) return;
    failWork(track, failure);
  }
  track.busy = false;
  draw();
}

// Subagents that are open are asked now and then.
async function refreshSubagents(of, area) {
  const { tracks } = of;
  const seen = new Set([...area.querySelectorAll('[data-track]')].map((element) => element.getAttribute('data-track')));
  for (const id of seen) {
    const track = tracks.get(id);
    if (!track || track.busy || !track.newer || isStuck(track, workedBy(of))) continue;
    try {
      const page = await askWork(track, { after: track.newer });
      if (of.tracks !== tracks) return;
      absorbWork(track, page, 'after');
    } catch (failure) {
      if (of.tracks !== tracks) return;
      failWork(track, failure);
    }
    draw();
  }
}
setInterval(() => { if (work.poll) refreshSubagents(work, document); }, 4000);

function isAtEnd() {
  const list = document.getElementById('messages');
  return !list || !list.isConnected || list.scrollHeight - list.scrollTop - list.clientHeight < 4;
}

function subagentTab(who) {
  const found = agentAt(who);
  const count = found ? subagentsOf(found.machine, found.agent.name).length : 0;
  return count ? `Subagents ${count}` : 'Subagents';
}

function workView(who = workedBy()) {
  if (!who) return empty('ROBOT', 'No agent is chosen', 'Choose one in Agents.');
  if (work.subagent) return lateView(agentScript, 'subagentView', who);
  const title = titleOf(who);
  const choose = (tab) => {
    Object.assign(work, { tab, fresh: 0, shown: WORK_STEP });
    draw();
  };
  const tabs = segmented('work-tab', [['work', 'WRENCH', 'Work'], ['subagents', 'TREE_STRUCTURE', subagentTab(who)], ['with', 'CHAT_TEXT', 'With others'], ['about', 'GEAR', 'Its settings']], work.tab, choose);
  const isTalk = ['work', 'with'].includes(work.tab);
  return h('div', { key: `work ${who}`, class: 'fills work' },
    h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack, { tip: 'Back (Esc)' }),
      isNarrow() ? [agentName(who, { kind: 'title', tag: 'h1', grow: true, whose: true }), conversationAbout(who)]
        : [h('span', { key: 'named', class: 'line grow' }, agentName(who, { kind: 'title', tag: 'h1', whose: true }), conversationAbout(who)), tabs], talkMenu(who)),
    isTalk && whereIs(who, true),
    isNarrow() && tabs,
    work.tab === 'about' ? lateView(roomScript, 'aboutView', who) : work.tab === 'subagents' ? lateView(agentScript, 'subagentsView', who) : !workScript.made ? h('div', { key: 'coming', class: 'fills' }, lateView(workScript)) : work.tab === 'work' ? workScript.made.workList(who, title) : workScript.made.talksList(who),
    isTalk && composer(who));
}

