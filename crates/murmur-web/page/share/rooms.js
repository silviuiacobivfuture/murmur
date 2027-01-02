// The rooms of others, as their machines show them: one for each person and room. What
// ended stays until the Human has read it, with all that they wrote and did not send.

// Older than this, an end is no news any more after the page was loaded again.
const OLD_END = DAY;
const keyOfShared = (room, human) => `shared ${room} ${human || ''}`;
const nameOfRoom = (id) => (rooms().find((room) => room.id === id) || { name: (state.status && state.status.room) || 'another room' }).name;

// Puts what the computer said of one room together by person.
function borrowedIn(room, { got, views = [], at: seen }) {
  const people = new Map();
  const of = (human) => {
    const key = keyOfShared(room, human);
    if (!people.has(key)) people.set(key, { key, room, room_name: nameOfRoom(room), human, level: sharedOne(key)?.level || 'view', until: null, machines: [], skew: 0 });
    return people.get(key);
  };
  for (const { human, level, until, machines: names_, trusted } of got) Object.assign(of(human), { level, until, names: names_, trusted });
  for (const { human, machine, state: how } of views) {
    const one = of(human);
    const view = (how && how.open) || null;
    one.machines.push({ machine, view, is: view ? 'open' : how });
    // The clock of the owner's machine counts, and not this one.
    if (view) Object.assign(one, { level: view.level, until: view.until, skew: view.now - seen });
  }
  return [...people.values()].map((one) => ({ ...one, is: howIs(one) }));
}

const clockOfOwner = ({ skew }) => Date.now() + skew;
function howIs(one) {
  if (one.until && clockOfOwner(one) >= one.until) return 'ended';
  const all = one.machines.map(({ is }) => is);
  if (all.includes('open')) return 'open';
  // Given, and not looked at yet.
  if (!all.length) return 'coming';
  return all.every((is) => is === 'ended') ? 'ended' : 'away';
}

const viewsOf = (one) => one.machines.filter(({ view }) => view).map(({ view }) => view);
const itemsOf = (one) => viewsOf(one).flatMap(({ machine, approvals, questions, dialogs }) => [
  ...dialogs.map((item) => ({ kind: 'dialog', item, machine })),
  ...questions.filter(({ event }) => event.question).map((item) => ({ kind: 'question', item, machine })),
  ...approvals.filter(messageOf).map((item) => ({ kind: 'approval', item, machine }))]);

// Compares what is there now with what was there before, so that nothing just vanishes.
function settleShares() {
  for (const [room, told] of shares.rooms) {
    const fresh = borrowedIn(room, told);
    for (const one of fresh) {
      const before = shares.known.get(one.key);
      if (!before && one.is === 'ended' && clockOfOwner(one) - one.until > OLD_END) continue;
      keepFrom(before || { machines: [], is: one.is }, one);
      shares.known.set(one.key, one);
    }
    for (const one of shares.known.values()) {
      if (one.room === room && !fresh.some(({ key }) => key === one.key)) endShare(one);
    }
  }
  shares.waits = shares.waits.filter((wait) => stillWaits(wait));
}

// What the page itself knows of a borrowed room goes on with each look.
function keepFrom(before, one) {
  one.older = before.older || new Map();
  one.titles = before.titles || new Map();
  const open = new Set(itemsOf(one).map(({ item }) => idOf(item.id)));
  const gone = itemsOf(before).filter(({ item }) => !open.has(idOf(item.id)));
  if (gone.length) cardsMoved = Date.now();
  for (const { kind, item } of itemsOf(one)) one.titles.set(idOf(item.id), titleOfShared(kind, item, one));
  if (one.is === 'ended') {
    Object.assign(one, { older: new Map(), isRead: before.isRead && before.is === 'ended' });
    if (before.is !== 'ended') say(`Your access to the room of ${personOf(one.human)} ended`);
  }
}

// The owner ended it, so the computer does not name it any more.
function endShare(one) {
  if (one.is === 'ended') return;
  Object.assign(one, { is: 'ended', isGone: true, machines: [], older: new Map() });
  say(`Your access to the room of ${personOf(one.human)} ended`);
}

const borrowed = () => [...shares.known.values()].filter((one) => !(one.is === 'ended' && one.isRead && !textsOf(one).length));
const isOpenShare = ({ is }) => is !== 'ended';
const sharedOne = (key) => shares.known.get(key);

function leaveShare(one) {
  for (const { drop } of textsOf(one)) drop();
  one.isRead = true;
  if (one.isGone) shares.known.delete(one.key);
  if (shares.open && shares.open.key === one.key && state.view === 'Shared') {
    shares.open = null;
    goBack();
  }
  draw();
}

// What was written and never sent. `isLost`: there is nothing left that it could go to.
const draftKey = (one, to) => `${one.key} ${to}`;
function setDraft(key, text, label) {
  if (text) shares.drafts.set(key, { text, label });
  else shares.drafts.delete(key);
}
const draftAt = (key) => (shares.drafts.get(key) || { text: '' }).text;

function textsOf(one) {
  const all = [...shares.drafts].filter(([key, { text }]) => key.startsWith(`${one.key} `) && text.trim())
    .map(([key, { text, label }]) => ({ key, text, label, drop: () => shares.drafts.delete(key) }));
  const { picks = new Map(), answered = new Set() } = here.elsewhere.get(one.key) || {};
  for (const [id, list] of picks) {
    const text = list.flatMap((pick) => [pick.own && pick.other, pick.noted && pick.notes]).filter((part) => part && part.trim()).join('\n');
    if (text && !answered.has(id)) all.push({ key: `${one.key} ${id}`, text, label: `Answer to: ${one.titles?.get(id) || 'a question of Claude'}`, drop: () => picks.delete(id) });
  }
  return all;
}

// Those whose question was answered by somebody else, or whose agent is gone.
// Less access than before makes a text just as useless, also while a machine is away.
function lostTexts(one) {
  const open = new Set([...itemsOf(one).map(({ item }) => idOf(item.id)), ...agentsOfShared(one).map(({ who }) => who)]);
  const isAway = (to) => one.machines.some(({ machine, is }) => is === 'away' && to.endsWith(`@${machine}`));
  // An answer on its way is not lost yet.
  return textsOf(one).filter(({ key }) => {
    const to = key.slice(one.key.length + 1);
    if (one.is === 'ended' || !(to.includes('@') ? mayWrite(one, to) : mayAnswer(one))) return true;
    return one.is === 'open' && !(open.has(to) || isAway(to) || isPending((action) => action.draft === key));
  });
}
const hasTyped = () => [...shares.known.values()].some((one) => textsOf(one).length > 0);

const agentsOfShared = (one) => viewsOf(one).flatMap(({ machine, agents }) => agents.map((agent) => ({ agent, machine, who: `${agent.name}@${machine}` })));

// The owner has to say yes. This page is not told what they said, so it looks at what the
// agent does now.
function stillWaits({ key, danger, who }) {
  const one = sharedOne(key);
  if (!one || one.is === 'ended') return false;
  const found = agentsOfShared(one).find((other) => other.who === who);
  if (danger === 'remove_agent') return Boolean(found) || one.is !== 'open';
  return danger !== 'start_unasked' || !found || found.agent.status === 'offline';
}

// Messages, newest first: what each look brought, and what was asked for besides.
function saidIn(one, who = null) {
  const all = new Map();
  for (const { machine, history } of viewsOf(one)) {
    for (const item of [...history, ...((one.older.get(machine) || {}).items || [])]) {
      const message = messageOf(asMessage(item));
      if (message && (!who || [receiverIn(message), writerAt(item, message)].includes(who))) all.set(idOf(item.id), { item, message, machine });
    }
  }
  return [...all.values()].sort((a, b) => earlier(b.item.timestamp, a.item.timestamp));
}
const receiverIn = (message) => `${message.to.agent}@${message.to.machine}`;
const writerAt = (item, message) => (message.from === 'user' ? null : `${message.from.agent}@${item.machine}`);

const PAGE = 50;
// Whether a machine may have more than what is known.
const mayHaveOlder = (one, machine) => viewsOf(one).some((view) => (!machine || view.machine === machine)
  && (one.older.has(view.machine) ? !one.older.get(view.machine).isAll : view.history.length >= PAGE));

async function loadOlderShared(one, machine = null) {
  await Promise.all(viewsOf(one).filter((view) => (!machine || view.machine === machine) && mayHaveOlder(one, view.machine)).map(async (view) => {
    const known = one.older.get(view.machine) || { items: [], isAll: false, isLoading: false };
    if (known.isLoading) return;
    one.older.set(view.machine, known);
    Object.assign(known, { isLoading: true, failure: null });
    draw();
    const before = [...view.history, ...known.items].map(({ timestamp }) => timestamp).sort(earlier)[0];
    try {
      const { answer } = await call('asks/share', { ask: 'guest', machine: view.machine, guest: { look: { before } } }, 80000, one.room);
      if (answer.view) {
        known.items.push(...answer.view.history);
        known.isAll = answer.view.history.length < PAGE;
      } else known.failure = refusalWords(answer.refused, one);
    } catch (failure) {
      known.failure = failure;
    }
    known.isLoading = false;
  }));
  draw();
}
