// Everything an agent exchanged with the Human and with other agents. Messages
// come from the shared history, prompts of the terminal from the agent's work.

const TALKS = 60;
// Longer texts are cut until they are opened.
const TALK_EXCERPT = 320;

const newTalks = () => ({
  items: new Map(), entries: [], loaded: false, complete: false, loading: false, failure: null, until: 0,
  // The state of the history that this belongs to.
  seen: null, filter: 'all',
});

// Loads the newest again whenever the history has changed.
function refreshTalks() {
  const { talks } = work;
  if (work.tab !== 'with' || talks.loading || talks.seen === log.version || Date.now() < talks.until || !isOnline()) return;
  loadTalks(false);
}

async function loadTalks(isOlder) {
  const { talks } = work;
  if (talks.loading || (isOlder && (!talks.loaded || talks.complete || talks.failure || !isOnline()))) return;
  const seen = log.version;
  const [oldest] = talks.entries;
  const before = isOlder && oldest ? `&before=${timeOf(oldest.item.timestamp)}` : '';
  talks.loading = true;
  try {
    const page = await call(`history?limit=${TALKS}&with=${workedBy()}${before}`);
    if (work.talks !== talks) return;
    absorbTalks(talks, page, isOlder);
    if (!isOlder) talks.seen = seen;
    talks.failure = null;
  } catch (failure) {
    if (work.talks !== talks) return;
    Object.assign(talks, { failure, until: Date.now() + 8000 });
  }
  talks.loading = false;
  draw();
}

function absorbTalks(talks, page, isOlder) {
  const isFull = page.length === TALKS;
  for (const item of page) item.key = idOf(item.id);
  const fresh = page.filter((item) => !talks.items.has(item.key)).length;
  // With a gap to what is known, only the newest are kept.
  if (!isOlder && isFull && fresh === page.length) {
    talks.items.clear();
    talks.complete = false;
  }
  if (!isFull && (isOlder || !talks.loaded)) talks.complete = true;
  for (const item of page) {
    const known = talks.items.get(item.key);
    // A text that was loaded in full stays.
    talks.items.set(item.key, known && known.whole ? { ...item, event: known.event, cut: false, whole: true } : item);
  }
  if (!isOlder && talks.loaded && work.tab === 'with' && !isAtEnd()) {
    work.fresh += fresh;
    work.shown += fresh;
  }
  talks.loaded = true;
  sortTalks(talks);
}

function sortTalks(talks) {
  talks.entries = [];
  const all = [...talks.items.values()].sort((a, b) => earlier(a.timestamp, b.timestamp) || (a.key < b.key ? -1 : 1));
  for (const stored of all) {
    const item = asMessage(stored);
    const message = messageOf(item);
    if (!message) continue;
    const to = receiverOf(message);
    const last = talks.entries.at(-1);
    const copy = { key: item.key, to, state: item.state };
    // What went to a group is stored once for each agent in it.
    if (last && message.team && isSameSend(last, item, message, to)) last.copies.push(copy);
    else talks.entries.push({ key: item.key, item, message, copies: [copy], asks: Boolean(stored.event.question), at: item.timestamp.millis });
  }
}

const startOf = (text) => text.trim().slice(0, 200);

// Messages and prompts in the order of their time. Claude gets messages as
// prompts too, so those are left out.
function talkEntries(who) {
  const { entries, filter } = work.talks;
  const track = work.tracks.get(null);
  const said = new Set(entries.filter(({ message }) => message.from === 'user').map(({ message }) => startOf(message.text)));
  const typed = !track ? [] : [...track.entries.values()].filter((entry) =>
    entry.actor === 'human' && entry.kind === 'text' && entry.at && !said.has(startOf(entry.text)));
  const all = [...entries, ...typed.map((prompt) => ({ key: entryKey(prompt), prompt, at: prompt.at }))];
  const isHuman = ({ prompt, item, message }) => {
    if (prompt) return true;
    const author = authorOf(item, message);
    return !author || author === receiverOf(message);
  };
  const wanted = filter === 'all' ? all : all.filter((entry) => isHuman(entry) === (filter === 'human'));
  return wanted.sort((a, b) => a.at - b.at).map((entry) => ({ ...entry, who }));
}

function talksList(who) {
  const { talks } = work;
  const choose = (filter) => {
    Object.assign(talks, { filter });
    Object.assign(work, { shown: WORK_STEP, fresh: 0 });
    draw();
  };
  const all = talkEntries(who);
  const visible = all.slice(-work.shown);
  const hasMore = visible.length < all.length || !talks.complete;
  const track = work.tracks.get(null);
  const [first] = track && track.older ? track.entries.values() : [];
  // From here on the prompts of the terminal are known.
  const place = first ? visible.findIndex(({ at }) => at >= first.at) : -1;
  const views = visible.map(talkView);
  if (first) views.splice(place < 0 ? views.length : place, 0, promptsBegin(track));
  const failed = talks.failure && h('p', { key: 'failure', class: 'small warn' }, `Not up to date: ${talks.failure.message}. Fix: ${talks.failure.fix}`);
  return [
    segmented('talk-filter', [['all', 'STACK', 'Everybody'], ['human', 'USER', 'Human'], ['agents', 'CHAT_TEXT', 'Agents']], talks.filter, choose),
    !talks.loaded && !failed ? waitFor('Loading messages') : workScroll('with', `What ${nameIn(who)} exchanged with others`,
      hasMore && h('p', { key: 'more', class: 'earlier' }, talks.failure ? button('Load earlier messages', () => {
        talks.failure = null;
        loadTalks(true);
      }, { small: true, blocked: blocked() }) : faint('Loading earlier messages')),
      (!track || !track.loaded) && h('p', { key: 'typed', class: 'faint' }, 'Only what went through murmur. What was typed in its terminal cannot be read here now.'),
      views,
      !all.length && !hasMore && h('p', { key: 'nothing', class: 'faint' }, 'Nothing yet.'),
      failed),
  ];
}

const promptsBegin = (track) => h('div', { key: 'typed', class: 'line typed' },
  h('span', { class: 'faint grow' }, 'Above, what was typed in the terminal is not listed yet.'),
  button(track.busy ? 'Loading' : 'Look further back', () => loadWork(track), { small: true, look: 'bare', blocked: blocked() }));

// One message or prompt: from whom, to whom, and its start.
function talkView({ key, prompt, item, message, copies, asks, at: time, who }) {
  const author = prompt ? null : authorOf(item, message);
  const actor = prompt ? 'human' : actorOf(who, item, author);
  const human = item && otherAuthor(item);
  const look = prompt ? lookOf(null) : lookOf(author, human);
  const [to, kind] = prompt ? ['in the terminal', 'faint'] : talkRoute(who, item, message, author, asks);
  const state = copies && copies.length === 1 && copies[0].state && copies[0].state !== 'delivered' && look('delivery', deliveryOf(copies[0]));
  return h('article', { key, class: `message talk ${actor === 'human' ? 'mine' : ''}`, 'data-message': '', 'data-item': '', tabindex: -1 },
    h('span', { class: `bar ${actor}` }),
    h('div', { class: `line said-by ${look.paint}` }, whoIcon(look),
      grow(h('h2', { class: 'cut strong who-name', 'data-tip': author }, author ? titleOf(author) : human || 'You'), authorPlace(author, who),
        author && ownerMark(look), to && (kind ? h('span', { class: `cut small ${kind}` }, to) : to)),
      state && badge(state.icon, state.word, state.tone, state.about),
      h('span', { class: 'faint', 'data-tip': exact(time) }, when(time))),
    prompt ? entryText({ track: work.tracks.get(null) }, prompt) : talkText(key, message),
    message && message.attachments.length > 0 && h('div', { class: 'line' }, icon('PAPERCLIP', 14),
      faint(message.attachments.map(attachmentLine).join(' · '))));
}

// To whom it went, in the look of that one.
function talkRoute(who, item, message, author, asks) {
  const to = receiverOf(message);
  if (author && author === to) return [asks ? 'asks you' : 'to you', 'soft'];
  if (message.team) return [h('span', { class: 'line route' }, faint('to'), whoMark(`@${message.team}`)), null];
  if (to === who) return [author ? '' : `on ${item.machine}`, 'faint'];
  return [h('span', { class: 'line route' }, faint('to'), whoMark(to, nameIn(to))), null];
}

function talkText(key, { text }) {
  const at = `talk ${key}`;
  const open = work.opened.has(at);
  const stored = work.talks.items.get(key);
  const [body, isCut] = open ? [text, false] : excerpt(text, TALK_EXCERPT);
  const toggle = () => {
    toggleWork(at, work);
    if (!open && stored.cut) loadTalk(stored);
  };
  return [
    text.trim() && h('p', { key: 'text', class: 'text' }, isCut ? `${body}…` : body),
    open && stored.cut && note(stored.broken ? 'The rest was not loaded.' : 'Loading the rest'),
    (isCut || open || stored.cut) && h('div', { key: 'whole', class: 'line' }, button(open ? 'Show less' : 'Show all', toggle, { small: true })),
  ];
}

async function loadTalk(item) {
  const { talks } = work;
  try {
    const whole = await call(`item?id=${item.key}&at=${timeOf(item.timestamp)}`);
    talks.items.set(item.key, { ...item, event: whole.event, cut: false, whole: true });
    sortTalks(talks);
  } catch {
    item.broken = true;
  }
  if (work.talks === talks) draw();
}

// Shows more when the start comes near.
function moreWork(tab) {
  // A subagent has a button for it.
  if (tab === 'sub') return;
  if (tab === 'with') {
    if (talkEntries(workedBy()).length > work.shown) {
      work.shown += WORK_STEP;
      draw();
    } else loadTalks(true);
    return;
  }
  const track = trackOf(null);
  if (track.failure || !track.loaded) return;
  if (blocksOf(track).length > work.shown) {
    work.shown += WORK_STEP;
    draw();
  } else loadWork(track);
}
