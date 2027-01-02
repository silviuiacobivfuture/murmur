// Search over everything: agents, rooms and machines at once, and tasks, messages and
// files as the daemon finds them. And the history of what was decided.

const seek = { turn: 0, part: 'find', text: '', asked: '', items: [], tasks: [], next: null, busy: false, failure: null, timer: null, kind: '', agent: '', lines: null, more: null, isLoading: false, problem: null, stop: null };
const PATIENCE = 250;
const LONGEST = 25000;
const MOST_NAMES = 6;

function seekHere() {
  if (seek.turn !== here.turn) Object.assign(seek, { turn: here.turn, asked: '', items: [], tasks: [], next: null, busy: false, failure: null, agent: '', lines: null, more: null, isLoading: false, problem: null });
  return seek;
}

// `part` is `find`, `past` for what was decided, or `did` for who did what to tasks.
function openSeek(text = null, part = 'find') {
  seekHere();
  if (part === 'did') choosePast('task', '');
  seek.part = part === 'did' ? 'past' : part;
  if (text !== null) seek.text = text;
  openView('Search');
  if (part === 'find') wantFocus('seek');
}

async function askWords(before = null) {
  seek.timer = null;
  if (isLocked()) {
    draw();
    return;
  }
  const { turn } = here;
  const words = seek.text.trim();
  // The one before is of no use any more, also not to the line.
  if (seek.stop) seek.stop.abort();
  const stop = new AbortController();
  seek.stop = stop;
  const late = setTimeout(() => stop.abort(), LONGEST);
  Object.assign(seek, { busy: true, asked: words, ...(!before && { items: [], tasks: [], next: null }), failure: null });
  draw();
  try {
    const reply = await call('asks/find', { ask: 'words', text: words, before, limit: 30 }, LONGEST, null, stop);
    // Something else was typed meanwhile.
    if (turn !== here.turn || seek.stop !== stop) return;
    Object.assign(seek, { items: [...seek.items, ...reply.items], tasks: before ? seek.tasks : reply.tasks, next: reply.next });
  } catch (failure) {
    if (turn !== here.turn || seek.stop !== stop) return;
    if (isPinMissing(failure)) seek.asked = '';
    else seek.failure = failure;
  } finally {
    clearTimeout(late);
  }
  seek.stop = null;
  seek.busy = false;
  draw();
}

function typed(value) {
  seek.text = value;
  clearTimeout(seek.timer);
  if (value.trim().length > 1) seek.timer = setTimeout(askWords, PATIENCE);
}

function seekView() {
  const { part } = seekHere();
  return [
    h('header', { key: 'head', class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack, { tip: 'Back (Esc)' }), grow(h('h1', { class: 'cut title' }, part === 'find' ? 'Search' : 'History'))),
    segmented('What to look at', [['find', 'MAGNIFYING_GLASS', 'Search'], ['past', 'CLOCK', 'What was decided']], part, (next) => {
      seek.part = next;
      draw();
    }),
    ...(part === 'find' ? findPart() : pastPart()),
  ];
}

function findPart() {
  const { text, asked, items, tasks, next, busy, failure } = seek;
  const words = text.trim();
  const isShort = words.length < 2;
  if (!isShort && !isLocked() && !busy && asked !== words && !seek.timer) askWords();
  const names = isShort ? [] : find({ purpose: 'go', query: text }).filter((one) => !one.action && !one.router && !one.all).slice(0, MOST_NAMES);
  const files = items.flatMap((item) => filesOf(item).filter(({ name }) => contains(words, name)).map((file) => ({ file, item })));
  const talks = items.filter((item) => saidIn(item));
  const isNothing = !isShort && !busy && !failure && asked === words && !names.length && !tasks.length && !items.length;
  return [
    h('div', { key: 'field', class: 'line' }, field('seek', 'Words in messages, tasks and files', text, typed, { icon: 'MAGNIFYING_GLASS', enterkeyhint: 'search', type: 'search', onkeydown: (event) => { if (event.key === 'Enter' && !isShort) askWords(); } })),
    scopePart(),
    isLocked() ? lockedPart() : h('p', { key: 'said', class: 'small soft', role: 'status' }, isShort ? `Type at least two letters. This looks in ${others.isOn && otherRooms().length ? 'all of your rooms' : `the room ${state.status.room}`}.` : busy ? 'Looking' : isNothing ? '' : next ? 'There may be more further back' : 'All of this room was looked at'),
    !isLocked() && failure && h('div', { key: 'failure', class: 'notice bad' }, h('h2', { class: 'strong' }, 'The search did not work'), failureLines(failure), line(button('Try again', () => askWords()))),
    !isLocked() && othersPart(words),
    isNothing && !isLocked() ? empty('MAGNIFYING_GLASS', 'Nothing was found', next ? 'It may be further back.' : 'Try other words. All of your words have to be in it.', next && button('Look further back', () => askWords(next), { look: 'primary' }))
      : column('seek', WIDEST,
        names.length > 0 && section('names', 'Agents, rooms and pages', null, block({ class: 'rows' }, names.map((target) => foundLine(target)))),
        !isLocked() && [tasks.length > 0 && section('tasks', `Tasks (${tasks.length})`, null, block({ class: 'rows' }, tasks.map((task) => taskLine(task)))),
        files.length > 0 && section('files', `Files (${files.length})`, null, block({ class: 'rows' }, files.map(({ file, item }, index) => fileLine(file, item, index)))),
        talks.length > 0 && section('messages', `Messages and texts (${talks.length}${next ? ' so far' : ''})`, null, block({ class: 'rows' }, talks.map((item) => talkLine(item, words)))),
        busy && !items.length && waitFor('Looking'),
        next && !isShort && h('div', { key: 'more', class: 'line' }, button(busy ? 'Looking further back' : 'Look further back', () => askWords(next), { blocked: blocked() || (busy ? 'It is looking' : null) }))]),
  ];
}

const filesOf = ({ event }) => {
  const message = event.message || (event.to_subagent && event.to_subagent.message);
  return event.clip_files || (message && message.attachments) || [];
};
function saidIn({ event }) {
  const message = event.message || (event.to_subagent && event.to_subagent.message) || event.answer || event.question;
  const text = message ? message.text : event.clip_text;
  return text && seek.asked.toLowerCase().split(/\s+/).every((one) => text.toLowerCase().includes(one)) ? text : null;
}

function foundLine(target) {
  const [glyph, tone, name, about] = describeFound(target);
  return row({ key: `name ${keyOfFound(target)}`, height: null, bleed: true, leads: true }, () => choose({ purpose: 'go', files: [], query: '' }, target), icon(glyph, 20, tone),
    h('span', { class: 'lines grow' }, target.to && agentAt(target.to) ? agentName(target.to, { full: true, whose: true }) : word(name, 'medium'), h('span', { class: 'small soft cut' }, about)));
}

// Who it is from and to, and what opens it.
function placeOfItem(item) {
  const shown = asMessage(item);
  const message = messageOf(shown);
  if (!message) return { about: `Shared clipboard, from ${item.machine}`, open: () => openView('Clipboard') };
  const author = authorOf(shown, message);
  const to = message.team ? `@${message.team}` : receiverOf(message);
  const isAnswer = item.event.answer || item.event.question;
  const who = message.team ? to : author || to;
  const person = otherAuthor(shown);
  const from = author || person ? whoMark(author, author ? titleOf(author) : person, person) : whoMark(null, 'You');
  const about = h('span', { class: 'line route' }, from, faint('to'), isAnswer || author === to ? whoMark(null, 'you') : whoMark(to));
  return { about, open: () => {
    openConversation(who);
    withScript(chat, ({ jumpTo }) => jumpTo(idOf(item.id)));
  } };
}

// The words that were found stand out, with a little of what is around them.
function aroundWords(text, words) {
  const flat = unmarked(text).replace(/\s+/g, ' ');
  const all = words.toLowerCase().split(/\s+/).filter(Boolean);
  const first = Math.min(...all.map((one) => flat.toLowerCase().indexOf(one)).filter((at_) => at_ >= 0), flat.length);
  const start = Math.max(0, first - 50);
  const [part_, isCut] = excerpt(flat.slice(start), 170);
  const said = `${start ? '… ' : ''}${part_}${isCut ? ' …' : ''}`;
  const pattern = new RegExp(`(${all.map((one) => one.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')})`, 'gi');
  return said.split(pattern).map((one, index) => (index % 2 ? h('mark', null, one) : one));
}

function talkLine(item, words) {
  const { about, open } = placeOfItem(item);
  return row({ key: `item ${idOf(item.id)}`, height: null, bleed: true, leads: true }, open, icon(item.event.clip_text !== undefined ? 'CLIPBOARD_TEXT' : 'CHAT_TEXT', 20),
    h('span', { class: 'lines grow' }, h('span', { class: 'two-lines' }, aroundWords(saidIn(item), words)), h('span', { class: 'small soft line route' }, about, faint(when(item.timestamp.millis)))));
}

function fileLine(file, item, index) {
  const { about, open } = placeOfItem(item);
  return h('div', { key: `file ${idOf(item.id)} ${index}`, class: 'line' }, row({ height: null, bleed: true }, open, icon('FILE', 20),
    h('span', { class: 'lines grow' }, h('span', { class: 'medium two-lines' }, oneLine(file.name, 120)), h('span', { class: 'small soft line route' }, faint(size(file.size)), about, faint(when(item.timestamp.millis))))),
  iconButton('DOWNLOAD_SIMPLE', `Save ${oneLine(file.name, 80)}`, () => saveFile(file)));
}
