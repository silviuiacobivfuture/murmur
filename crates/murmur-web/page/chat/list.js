// The messages of one conversation, the latest at the bottom, with the days between
// them, a line before the first new one, and what its agent does now.

const entriesOf = (who) => sorted.byName.get(who) || [];

function clockOf(millis) {
  const date = new Date(millis);
  return `${two(date.getHours())}:${two(date.getMinutes())}`;
}

const dayOf = (millis) => new Date(millis).toDateString();
function dayName(millis) {
  if (dayOf(millis) === dayOf(now())) return 'Today';
  if (dayOf(millis) === dayOf(now() - DAY)) return 'Yesterday';
  const date = new Date(millis);
  const year = date.getFullYear() === new Date(now()).getFullYear() ? '' : ` ${date.getFullYear()}`;
  return `${DAYS[date.getDay()]} ${date.getDate()} ${MONTHS[date.getMonth()]}${year}`;
}

function messageList(who) {
  const all = entriesOf(who);
  const runs = latePart(driveScript, 'runsOf', who) || [];
  const steps = latePart(workScript, 'chatSteps', who, all, runs.map(({ typed }) => typed)) || [];
  if (!all.length && (!(runs.length || steps.length) || hasOlder())) return noMessages(who);
  if (all.length) noteFresh(who, all);
  const entries = all.slice(-talk.shown);
  const more = all.length > entries.length || hasOlder();
  const folds = all.length ? exchangesOf(who, entries) : new Map();
  const rows = [];
  let day = null;
  // Commands and steps that are older than the loaded part come with it.
  const since = more ? entries[0]?.item.timestamp.millis || 0 : 0;
  const both = [...entries.map((entry) => ({ at: entry.item.timestamp.millis, entry })), ...[...steps, ...runs].filter((one) => one.at >= since)].sort((a, b) => a.at - b.at);
  const put = (at, view) => {
    if (dayOf(at) !== day) rows.push(h('p', { key: `day ${dayOf(at)}`, class: 'faint day' }, dayName(at)));
    day = dayOf(at);
    rows.push(view);
  };
  // What stands between two messages that are folded away is counted with them.
  let closed = null;
  let between = [];
  const open = () => {
    if (closed) rows[closed.place] = exchangeLine(closed.fold, closed.steps);
    closed = null;
    between.forEach(({ at, view }) => put(at, view()));
    between = [];
  };
  for (const one of both) {
    const { at, entry } = one;
    if (!entry) {
      if (closed) between.push(one);
      else put(at, one.view());
      continue;
    }
    const fold = folds.get(entry.key);
    if (closed && fold === closed.fold) {
      closed.steps += between.filter(({ isStep }) => isStep).length;
      between = [];
      continue;
    }
    open();
    if (fold && fold.keys[0] === entry.key) {
      put(at, exchangeLine(fold, 0));
      if (!fold.isOpen) {
        closed = { fold, steps: 0, place: rows.length - 1 };
        continue;
      }
    }
    if (talk.fresh.first === entry.key) rows.push(h('p', { key: 'new', id: 'first-new', class: 'first-new', role: 'separator' }, `${talk.fresh.count} new`));
    put(at, part('article', entry.key, messageSign(who, entry), () => messageView(who, entry)));
  }
  open();
  return h('div', {
    key: `messages ${who}`, id: 'messages', class: 'scroll edge messages', 'data-with': who, tabindex: 0,
    'aria-label': `Messages with ${nameIn(who)}`,
    onscroll: ({ target }) => {
      if (more) moreMessages();
      noteRest(target);
      const isAway = target.scrollHeight - target.scrollTop - target.clientHeight > 160;
      if (isAway === talk.away) return;
      talk.away = isAway;
      draw();
    },
  },
  more && h('p', { key: 'more', class: 'earlier' }, log.failure
    ? againOlder(`They did not load: ${clean(log.failure.message)}`)
    : faint('Loading earlier messages')),
  rows, latePart(driveScript, 'lockedRuns', who), latePart(workScript, 'whyNoSteps', who), nowLine(who));
}

// What was new when the conversation was opened keeps its line until it is left.
function noteFresh(who, all) {
  if (talk.fresh) return;
  const news = unreadOf(who, all);
  talk.fresh = { first: news.length ? news[0].key : null, count: news.length };
  talk.until = all.at(-1).item.timestamp.millis;
}

const againOlder = (tip) => button('Load earlier messages', () => {
  log.failure = null;
  loadOlder();
}, { small: true, tip, blocked: blocked() });

function noMessages(who) {
  if (!log.loaded) return waitFor('Loading messages');
  if (hasOlder() && !log.failure) {
    loadOlder();
    return waitFor('Looking for earlier messages');
  }
  if (hasOlder()) return block({}, failureLines(log.failure), h('div', { class: 'line' }, againOlder()));
  return empty('CHAT_TEXT', `No messages with ${isGroup(who) ? plural(inGroup(who).length, 'agent', 'agents') : nameIn(who)} yet`, whyNobody(who)
    ? 'You can write to it once an agent is in it.'
    : "Write below. Your own messages are delivered without approval, unless the agent's policy is Inbox or Block.");
}

// Why an agent does not answer, in the words of murmur-proto: the page, the window, the
// command and the log say the same.
const noAnswerOf = (who) => (state.status.no_answers || []).find(({ agent }) => at(agent) === who);

function waitingFor({ waits = [] }) {
  const named = waits.length > 3 ? [...waits.slice(0, 3), `${waits.length - 3} more`] : waits;
  return named.length > 0 && `Messages wait for it from ${named.length > 1 ? `${named.slice(0, -1).join(', ')} and ${named.at(-1)}` : named[0]}.`;
}

function noAnswerLine(about, one, ways_) {
  if (one.over) return about('CHECK_CIRCLE', 'good', `Answers again, ${when(one.over)}`, faint(`Before: ${oneLine(one.what, 120)}`));
  const isGone = typeof one.cause === 'object' && 'machine' in one.cause;
  const isStop = one.what.startsWith('Stopped') || one.cause === 'ended';
  const [glyph, tone] = isStop ? ['WARNING_CIRCLE', 'bad'] : [isGone ? 'WIFI_SLASH' : 'WARNING', 'warn'];
  const more = [one.since > 0 && when(one.since), one.times > 1 && `${one.times} times`].filter(Boolean).join(', ');
  return about(glyph, tone, `${oneLine(one.what, 120)}${more && `, ${more}`}`, [note([one.means, waitingFor(one), one.next].filter(Boolean).map((text) => oneLine(text, 400)).join(' ')),
    line(button('See the log', () => openLog(isGone ? 'machines' : 'events'), { small: true })), ways_]);
}

// Who works now, and with what. An agent that does not answer says why, and what to do.
function nowLine(who) {
  const about = (glyph, tone, text, more) => h('div', { key: 'now', class: 'now', role: 'note' }, h('p', { class: `line ${tone}` }, icon(glyph, 16, tone), h('span', { class: 'medium small' }, text)), ...[more].flat());
  if (isGroup(who)) {
    const busy = inGroup(who).filter((one) => agentLook(agentAt(one).machine, agentAt(one).agent).icon === 'LIGHTNING');
    return busy.length > 0 && about('LIGHTNING', 'good', busy.length > 3 ? `${busy.length} agents work now` : `${busy.map((one) => nameIn(one)).join(', ')} ${busy.length === 1 ? 'works' : 'work'} now`);
  }
  const found = agentAt(who);
  if (!found) return null;
  const { agent, machine } = found;
  const silent = noAnswerOf(who);
  const isWorking = machine.online && agent.status === 'working';
  if (silent && !(isWorking && (silent.over || silent.cause === 'works'))) return noAnswerLine(about, silent, latePart(ways, 'goOnPart', who));
  if (!machine.online) return null;
  if (isWorking) return about('LIGHTNING', 'good', `Works: ${oneLine(agent.activity, 120) || 'no details yet'}`, faint([lasting('Since', agent.since).replace('Since for', 'For'), silent && !silent.over && waitingFor(silent)].filter(Boolean).join('. ')));
  const stopped = stoppedOf(machine, agent);
  return stopped && about(stopped.icon, stopped.tone, `${stopped.word}, ${when(stopped.at)}`, [note(stopped.about), latePart(ways, 'goOnPart', who)]);
}

// Down to the newest. If something new is further up than that, first to there.
function jumpButton(who) {
  const list = document.getElementById('messages');
  if (!talk.away || !list || list.getAttribute('data-with') !== who) return null;
  const news = unreadOf(who, entriesOf(who)).length;
  return h('div', { key: 'jump', class: 'newest' }, button(news ? `${news} new` : 'Newest', toNewest, { icon: 'ARROW_DOWN', id: 'to-newest', tip: 'To the newest message (G)' }));
}

function toNewest() {
  const list = document.getElementById('messages');
  if (!list) return false;
  list.scrollTop = list.scrollHeight;
  talk.away = false;
  draw();
  return true;
}

// Shows one message, also if it was not loaded yet.
async function jumpTo(key) {
  const who = talk.selected;
  for (let tries = 0; !log.items.has(key) && hasOlder() && tries < 20; tries += 1) {
    await loadHistory(log.sorted[0].timestamp);
    if (log.failure) break;
  }
  if (talk.selected !== who) return;
  const all = entriesOf(who);
  const place = all.findIndex((entry) => entry.copies.some((copy) => copy.key === key));
  if (place < 0) {
    addProblem('This message was not found', { code: 'page.message', message: 'it is not in this chat', why: 'its time to be kept is over, or it was to somebody else', fix: 'look for it in the other chats' });
    draw();
    return;
  }
  talk.shown = Math.max(talk.shown, all.length - place + 10);
  talk.jump = all[place].key;
  // One that is folded away is opened with all around it.
  talk.spread.add(talk.jump);
  talk.found = talk.jump;
  draw();
}
