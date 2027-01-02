// One pane: what its agent does, what it asks, and a line to write to it.
// Nothing here is a terminal, and no text of an agent is ever more than text.

const INK = /(\*\*[^*\n]+\*\*|`[^`\n]+`)/;
const inks = new Map();

// Headings, bold words and code get the colours that they have in a terminal.
function ink(text) {
  if (!inks.has(text)) {
    if (inks.size > 600) inks.clear();
    const parts = [];
    for (const [index, part] of text.split('\n').entries()) {
      if (index) parts.push(['', '\n']);
      if (/^#{1,6} /.test(part)) parts.push(['ink-head', part]);
      else {
        for (const piece of part.split(INK)) {
          if (!piece) continue;
          if (INK.test(piece)) parts.push(piece[0] === '`' ? ['ink-code', piece.slice(1, -1)] : ['ink-bold', piece.slice(2, -2)]);
          else parts.push(['', piece]);
        }
      }
    }
    inks.set(text, parts);
  }
  return inks.get(text).map(([kind, part]) => (kind ? bit(kind, part) : part));
}

const percent = (part) => `${(part * 100).toFixed(3)}%`;

function paneView(pane, box, isFramed) {
  const who = whoIn(pane);
  const isFocused = pane.id === tabNow().focus;
  const found = who && agentAt(who);
  return h('section', {
    key: pane.id, class: `hd-pane ${isFramed ? 'framed' : ''} ${isFocused ? 'focused' : ''}`, 'data-pane': pane.id, 'data-drop': found ? who : null,
    'aria-label': `Pane: ${paneTitle(pane)}${isFocused ? ', has the focus' : ''}`,
    css: { left: percent(box.x), top: percent(box.y), width: percent(box.w), height: percent(box.h) },
  }, h('div', { class: 'hd-inside' },
    isFramed && h('h2', { key: 'title', class: 'hd-pane-title' }, paneHead(pane)),
    who ? [
      found && latePart(driveScript, 'gauges', who),
      feedView(pane, who, found),
      askedView(pane, who),
      found && composer(who, `prompt-${pane.id}`),
      footView(pane, who, found),
    ] : [pane.place ? pageView(pane) : chooserView(pane), footView(pane)]));
}

// What has to change for the work to look different.
function signOf(feed, who) {
  const tracks = [...feed.tracks.values()].map(({ entries, version, loaded, busy, failure, older }) => [
    version, loaded, busy, failure && failure.message, older, [...entries.values()].some((entry) => entry.busy)]);
  const { agent } = agentAt(who);
  return JSON.stringify([tracks, feed.shown, feed.fresh, agent.status, agent.activity, state.connection, Math.floor(Date.now() / MINUTE)]);
}

function feedView(pane, who, found) {
  const feed = feedOf(pane);
  const id = `feed-${pane.id}`;
  const track = trackOf(null, feed);
  const { whyNoWork, whyNoTrack, trackView } = workScript.made || {};
  const reason = trackView ? whyNoWork(who) || whyNoTrack(who, track) : lateView(workScript);
  const sign = reason ? '' : signOf(feed, who);
  // To draw hundreds of lines in each pane for every letter that is typed is slow.
  // `held` tells that something was just opened.
  if (sign && !feed.held && feed.drawn.get(id) === sign && document.getElementById(id)) return h('div', { key: 'feed', 'data-kept': true });
  feed.drawn.set(id, sign);
  const runs = Boolean(found) && found.machine.online && found.agent.status === 'working';
  return h('div', { key: 'feed', class: 'hd-feed-box' },
    h('div', {
      id, class: 'hd-feed scroll work', tabindex: 0, 'aria-label': `What ${nameIn(who)} did`,
      onscroll: (event) => scrolled(feed, event.target),
    }, reason || [
      trackView({ at: '', track, name: titleOf(who) }, runs, feed.shown),
      runs && h('p', { key: 'runs', class: 'hd-runs' }, `✻ ${oneLine(found.agent.activity, 200) || 'Working'}…`),
    ], !found && h('div', { key: 'gone', class: 'line hd-gone' },
      button('Show another agent', () => emptyPane(pane)), button('Close this pane', () => closePane(pane.id)))),
    feed.fresh > 0 && button(`↓ ${feed.fresh} new`, () => {
      feed.away = false;
      feed.fresh = 0;
      draw();
    }, { key: 'fresh', class: 'hd-fresh', 'aria-label': `${feed.fresh} new below` }));
}

const isAtBottom = (list) => list.scrollHeight - list.scrollTop - list.clientHeight < 8;

function scrolled(feed, list) {
  feed.away = !isAtBottom(list);
  if (feed.fresh && !feed.away) {
    feed.fresh = 0;
    draw();
  }
  if (list.scrollTop < 200) showEarlier(feed);
}

function showEarlier(feed) {
  const track = trackOf(null, feed);
  if (track.failure || !track.loaded || !workScript.made) return;
  if (workScript.made.blocksOf(track).length > feed.shown) {
    feed.shown += WORK_STEP;
    draw();
  } else loadWork(track);
}

// Drawing changes heights. What is read stays where it is, and an end stays the end.
function noteFeeds() {
  return visiblePanes().filter((pane) => pane.agent).map((pane) => {
    const list = document.getElementById(`feed-${pane.id}`);
    if (!list) return { pane };
    const top = list.getBoundingClientRect().top;
    const seen = [...list.querySelectorAll('[data-message]')].find((one) => one.getBoundingClientRect().bottom > top);
    return { pane, seen, offset: seen && seen.getBoundingClientRect().top - top };
  });
}

function keepFeeds(noted) {
  for (const { pane, seen, offset } of noted) {
    const list = document.getElementById(`feed-${pane.id}`);
    if (!list) continue;
    const feed = feedOf(pane);
    if (!feed.away && !feed.held) list.scrollTop = list.scrollHeight;
    else if (seen && seen.isConnected && list.contains(seen)) {
      const by = seen.getBoundingClientRect().top - list.getBoundingClientRect().top - offset;
      if (Math.abs(by) >= 1) list.scrollTop += by;
    }
    if (feed.held) feed.away = !isAtBottom(list);
    // Without anything to scroll nobody could ask for more.
    if (list.scrollHeight <= list.clientHeight && agentAt(whoIn(pane))) showEarlier(feed);
  }
  for (const { pane } of noted) feedOf(pane).held = false;
}

// What the agent asks, in the cards that the page has everywhere. They have a
// place of their own, so that news of the work never move the buttons.
function askedView(pane, who) {
  if (isOnScreen('Home')) return waitsOf(here.id, who).length > 0 && h('p', { key: 'asked', class: 'hd-pad blocked' }, 'It waits for you. Answer it in the Inbox beside this pane.');
  const open = askedIn(pane);
  const ended = talk.ended.filter(({ item, touched, at: since }) => dialogFrom(item) === who && (touched || Date.now() - since < FAREWELL));
  if (!open.length && !ended.length) return null;
  return h('div', {
    key: 'asked', id: `asked-${pane.id}`, class: `hd-asked scroll ${isSettling() || !isSteady() ? 'settling' : ''}`, role: 'group', 'aria-label': `${nameIn(who)} waits for you`,
  }, open.map((entry) => h('div', { key: keyOf(entry) }, waitingCard(entry, null))), ended.map(endedCard));
}

function footView(pane, who, found) {
  const more = menuKeyFor(`the pane ${paneTitle(pane)}`, () => paneMenu(pane));
  if (!who) return h('div', { key: 'foot', class: 'hd-foot' }, bit('cut grow', pane.place ? `view › ${titleOfPlace(pane.place)}` : 'nothing yet'), more);
  const [one] = agentsOf(spaceId()).filter((other) => other.who === who);
  const policy = found && look('policy', reach(found.machine, found.agent)[0]).word.toLowerCase();
  const parts = [
    found && found.agent.folder && ['folder', oneLine(found.agent.folder, 200)],
    ['who', who], one && [one.state, one.state], one && one.human && ['guest', `of ${one.human}`],
    policy && ['dim', policy],
  ].filter(Boolean);
  return h('div', { key: 'foot', class: 'hd-foot' }, bit('line grow', parts.map(([kind, text], index) => [
    index > 0 && dim('›'), bit(`cut ${kind}`, text)])), more);
}

// An empty pane asks which agent or view it shall show.
function chooserView(pane) {
  const isShown = ({ room, machine, name }) => (placeOfAgent(room, machine, name) ? 1 : 0);
  const agents = byPriority(agentsOf(spaceId())).sort((a, b) => isShown(a) - isShown(b));
  return h('div', { key: 'choose', class: 'hd-feed scroll hd-choose', id: `choose-${pane.id}` },
    h('p', { class: 'ink-head' }, 'What shall this pane show?'),
    h('p', { class: 'dim' }, agents.length ? '↑↓ move · enter show · esc back' : 'No agent is enabled in this workspace yet.'),
    agents.map((one, index) => rowButton(false, {
      key: one.who, id: `choose-${pane.id}-${index}`, 'aria-label': `${one.title}, ${one.who}, ${one.state}`,
    }, () => fillPane(pane.id, one), mark(one.state), agentName(one.who, { kind: 'strong', full: true, grow: true }), stateWord(one.state))),
    !agents.length && explainMissing({}),
    h('p', { class: 'ink-head' }, 'Or a view'),
    placesToGo().map(([view], index) => rowButton(false, { key: `view ${view}`, id: `choose-${pane.id}-${agents.length + index}` }, () => {
      focusPane(pane.id, false);
      openTab(view);
    }, viewCells(view))));
}

// The field grows with its text, up to a third of its pane.
function fitPrompts() {
  for (const text of document.querySelectorAll('.hd-pane .composer textarea')) {
    text.style.height = '0';
    text.style.height = `${Math.min(text.scrollHeight, Math.max(text.closest('.hd-pane').clientHeight / 3, 20))}px`;
  }
}
