// What an agent did, newest at the end, with everything to open.
//
// Nothing of it is stored on this device. It is read while somebody looks, and
// forgotten when the page is locked or shows another room.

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

function stopWork() {
  if (work.poll) work.poll.abort();
  work.poll = null;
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
  if (work.turn !== here.turn || state.phase === 'unpaired') {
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
  if (isSeen) refreshTalks();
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
async function followWork() {
  const poll = new AbortController();
  work.poll = poll;
  const track = trackOf(null);
  while (work.poll === poll) {
    const began = Date.now();
    const count = track.version;
    const isNews = track.loaded && track.newer;
    try {
      const page = await askWork(track, isNews ? { after: track.newer } : 'newest', isNews ? workWait() : 0, poll);
      if (work.poll !== poll) return;
      absorbWork(track, page, isNews ? 'after' : 'newest');
    } catch (failure) {
      if (work.poll !== poll) return;
      failWork(track, failure);
      work.poll = null;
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

// A subagent gets its ID a moment after the use of the tool was written down.
// Reading from there again tells it.
async function lookAgain(track, step) {
  const { of } = track;
  const { tracks } = of;
  const id = subagentOf(step);
  if (id) {
    tracks.set(id, newTrack(id, of));
    draw();
    return;
  }
  try {
    const page = await askWork(track, { after: step.tool.cursor });
    if (of.tracks !== tracks) return;
    for (const entry of page.entries) {
      const known = track.entries.get(entryKey(entry));
      if (known && entry.subagent) known.subagent = entry.subagent;
    }
    track.version += 1;
  } catch (failure) {
    if (of.tracks === tracks) addProblem('The subagent was not found', failure);
  }
  draw();
}

// Gets more of a long text. The first part replaces the start that is here.
async function loadBlock(track, entry) {
  if (entry.busy) return;
  const { of } = track;
  const { tracks } = of;
  const offset = entry.next || 0;
  Object.assign(entry, { busy: true, broken: null });
  draw();
  try {
    const { text, next, state: found } = await call('block', {
      agent: address(workedBy(of)), subagent: track.id, cursor: entry.cursor, block: entry.block, offset,
    }, 45000);
    if (found === 'ok') {
      Object.assign(entry, { text: offset ? entry.text + text : text, next, is_cut: next !== null, parts: (entry.parts || 0) + 1 });
    } else entry.broken = 'the transcript was replaced';
  } catch (failure) {
    entry.broken = failure.message;
  }
  entry.busy = false;
  if (of.tracks !== tracks) return;
  of.held = true;
  draw();
}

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
    work.tab === 'about' ? lateView(roomScript, 'aboutView', who) : work.tab === 'subagents' ? lateView(agentScript, 'subagentsView', who) : work.tab === 'work' ? workList(who, title) : talksList(who),
    isTalk && composer(who));
}

const workScroll = (tab, name, ...kids) => h('div', { key: tab, class: 'fills listed' },
  h('div', {
    id: 'messages', class: 'scroll edge messages', 'data-work': tab, tabindex: 0, 'aria-label': name,
    onscroll: () => {
      if (work.fresh && isAtEnd()) {
        work.fresh = 0;
        draw();
      }
      moreMessages();
    },
  }, ...kids),
  work.fresh > 0 && h('div', { key: 'fresh', class: 'fresh' }, button(`${work.fresh} new below`, () => {
    const list = document.getElementById('messages');
    list.scrollTop = list.scrollHeight;
    work.fresh = 0;
    draw();
  }, { icon: 'ARROW_DOWN', look: 'primary', small: true })));

function workList(who, title) {
  const reason = whyNoWork(who) || whyNoTrack(who);
  if (reason) return h('div', { key: 'none', class: 'fills' }, reason);
  const track = trackOf(null);
  const found = agentAt(who);
  const runs = Boolean(found) && found.machine.online && found.agent.status === 'working';
  return workScroll('work', `What ${title} did`, trackView({ at: '', track, name: title }, runs, work.shown));
}

// The blocks of a transcript. That of a subagent is inside the line of its use.
function trackView(place, runs, shown = Infinity) {
  const { track } = place;
  const { id, loaded, failure, skipped } = track;
  // Without a wish to see it, nothing of a subagent is read.
  if (id && !loaded && !track.busy && !failure) setTimeout(() => loadWork(track));
  const blocks = blocksOf(track);
  const visible = blocks.slice(-shown);
  const hasMore = Boolean(track.older) || visible.length < blocks.length;
  const said = [
    hasMore && h('p', { key: 'more', class: 'earlier' }, id || failure
      ? button(track.busy ? 'Loading' : 'Load earlier steps', () => {
        track.failure = null;
        loadWork(track);
      }, { small: true, blocked: blocked() })
      : faint('Loading earlier steps')),
    skipped > 0 && !hasMore && h('p', { key: 'skipped', class: 'faint' },
      `${plural(skipped, 'record', 'records')} of a kind that murmur does not know ${skipped === 1 ? 'is' : 'are'} not shown.`),
    visible.map((block) => blockPart(place, block, block === blocks.at(-1), runs)),
    !loaded && !failure && h('p', { key: 'loading', class: 'faint awaited' }, 'Loading'),
    loaded && !blocks.length && !hasMore && h('p', { key: 'nothing', class: 'faint' }, 'Nothing yet.'),
    failure && h('p', { key: 'failure', class: 'small warn' }, `Not up to date: ${failure.message}. Fix: ${failure.fix}`),
  ];
  return id ? h('div', { key: 'track', class: 'track', 'data-track': id }, said) : said;
}

// Why the work cannot be shown at all, with what helps.
function whyNoWork(who) {
  const found = agentAt(who);
  if (!found) return empty('ROBOT', 'This agent is not enabled now', 'Its work can be read again once it is back.');
  if (found.machine.is_foreign) {
    return empty('LOCK', `Only ${otherOf(found.machine)} can read this`, 'What an agent did stays with the Human it belongs to. You see what it exchanged with others.');
  }
  if (isLocked()) {
    return empty('LOCK', 'Locked', 'What an agent did can hold secrets, so it needs your PIN.',
      button('Unlock', () => openOverlay(pinPrompt('unlock')), { icon: 'LOCK_OPEN', look: 'primary' }));
  }
  return null;
}

function whyNoTrack(who, track = trackOf(null)) {
  const { machine } = agentAt(who);
  const { failure } = track;
  if (!track.loaded && !failure) return waitFor(`Reading what ${nameIn(who)} did`);
  if (!failure || track.entries.size) return null;
  const again = button('Try again', () => {
    track.failure = null;
    draw();
  }, { blocked: blocked() });
  switch (failure.code) {
    case 'work.pin_needed': return empty('LOCK', 'This needs a PIN', `${titleOf(who)} runs on ${machine.name}. What it did can hold secrets, so another machine shows it only in a room with a PIN.`,
      state.status.pin_set ? again : button('Set a PIN', () => openOverlay(pinPrompt('set')), { icon: 'LOCK', look: 'primary', blocked: blocked() }));
    case 'work.outdated': return empty('DOWNLOAD_SIMPLE', `murmur on ${machine.name} is too old for this`, 'Update that machine to see what its agents do.', updateButton(machine), again);
    case 'work.missing': return empty('HOURGLASS', 'Nothing to show yet', 'It appears after the current turn of the agent. If it never does, start the agent again.', again);
    case 'work.away': return empty('WIFI_SLASH', `${machine.name} cannot be reached`, 'What an agent did stays on its machine. It appears here when that machine is back.', again);
    default: return empty('WARNING_CIRCLE', 'The work was not loaded', `${failure.message}. ${failure.why}. Fix: ${failure.fix}.`, again);
  }
}
