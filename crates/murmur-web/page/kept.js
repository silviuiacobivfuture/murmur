// What this browser keeps of the conversations of each room: the texts that were not
// sent, and up to when each was read. Files are not kept.

const KEPT_TALKS = 'murmur-talks';
const MAX_KEPT_TEXT = 20000;
const kept = { rooms: {}, sign: '' };

function recallTalks() {
  try {
    const { rooms: all } = JSON.parse(localStorage.getItem(KEPT_TALKS)) || {};
    if (all && typeof all === 'object') kept.rooms = all;
  } catch {
    // Damaged, or storage is not allowed.
  }
}

function forgetTalks() {
  Object.assign(kept, { rooms: {}, sign: '' });
  try {
    localStorage.removeItem(KEPT_TALKS);
  } catch {
    // Then nothing was kept either.
  }
}

// Of the shown room. What was there before the first visit counts as read.
function keptHere() {
  const id = here.id || '';
  const known = kept.rooms[id];
  if (known && known.read && known.drafts) return known;
  kept.rooms[id] = { since: now(), read: {}, drafts: {} };
  return kept.rooms[id];
}

// Puts the texts back once the room is shown.
function restoreDrafts() {
  if (talk.isRestored) return;
  talk.isRestored = true;
  for (const [to, text] of Object.entries(keptHere().drafts)) {
    if (typeof text === 'string' && !talk.drafts.has(to)) talk.drafts.set(to, { ...newDraft(), text });
  }
}

const readUntil = (who) => {
  const { read, since } = keptHere();
  return Object.hasOwn(read, who) ? read[who] : since;
};
const isNews = (until) => ({ item, message }) => item.timestamp.millis > until && (message.from !== 'user' || Boolean(otherAuthor(item)));
const unreadOf = (who, all) => {
  const until = readUntil(who);
  return all.at(-1).item.timestamp.millis > until ? all.filter(isNews(until)) : [];
};

// Requests that ended, and that the Human has seen.
const isEndSeen = (key) => (keptHere().seen || []).includes(key);
function seeEnd(key) {
  const own = keptHere();
  own.seen = [...own.seen || [], key].slice(-50);
  draw();
}

// A conversation is read when its end is on the screen.
function noteSeen() {
  if (!state.status || !state.status.room) return;
  const own = keptHere();
  const list = document.getElementById('messages');
  const who = list && list.getAttribute('data-with');
  const last = who && !document.hidden && !talk.away && (sorted.byName.get(who) || []).at(-1);
  if (last && last.item.timestamp.millis > readUntil(who)) own.read[who] = last.item.timestamp.millis;
  own.drafts = {};
  for (const [to, { text, edit }] of talk.drafts) if (text.trim() && !edit) own.drafts[to] = text.slice(0, MAX_KEPT_TEXT);
  const sign = JSON.stringify({ rooms: kept.rooms });
  if (sign === kept.sign) return;
  kept.sign = sign;
  try {
    localStorage.setItem(KEPT_TALKS, sign);
  } catch {
    // It still applies until the page is closed.
  }
}
