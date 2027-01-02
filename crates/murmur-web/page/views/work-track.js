// The steps of an agent or a subagent as they are drawn, and why they cannot be.
// It is loaded with `work-entry.js` and `work-talks.js`, see `laterScript` in `shell.js`.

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

const earlierSteps = (track) => button(track.busy ? 'Loading' : 'Load earlier steps', () => {
  track.failure = null;
  loadWork(track);
}, { small: true, blocked: blocked() });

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
      ? earlierSteps(track)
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
  const more = {
    'work.pin_needed': state.status.pin_set ? again : button('Set a PIN', () => openOverlay(pinPrompt('set')), { icon: 'LOCK', look: 'primary', blocked: blocked() }),
    'work.outdated': [updateButton(machine), again],
  };
  return empty(...noTrackWords(who, failure), ...[more[failure.code] || again].flat());
}

// Why the work was not read: a sign, that in a few words, and what helps.
function noTrackWords(who, failure) {
  const { machine } = agentAt(who);
  switch (failure.code) {
    case 'work.pin_needed': return ['LOCK', 'This needs a PIN', `${titleOf(who)} runs on ${machine.name}. What it did can hold secrets, so another machine shows it only in a room with a PIN.`];
    case 'work.outdated': return ['DOWNLOAD_SIMPLE', `murmur on ${machine.name} is too old for this`, 'Update that machine to see what its agents do.'];
    case 'work.missing': return ['HOURGLASS', 'Nothing to show yet', 'It appears after the current turn of the agent. If it never does, start the agent again.'];
    case 'work.away': return ['WIFI_SLASH', `${machine.name} cannot be reached`, 'What an agent did stays on its machine. It appears here when that machine is back.'];
    default: return ['WARNING_CIRCLE', 'The work was not loaded', `${failure.message}. ${failure.why}. Fix: ${failure.fix}.`];
  }
}

workScript.made = { workList, talksList, refreshTalks, moreWork, blocksOf, workScroll, trackView, whyNoWork, whyNoTrack, tendChat, chatSteps, whyNoSteps };
