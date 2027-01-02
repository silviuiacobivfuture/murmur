// A message that passed between two agents, in the chat of each of the two, and long
// exchanges between them, of which only the end is open.

// The other side, seen from the chat of one of them. Nothing if a Human wrote the message,
// or if it answers one.
function partnerOf(who, { item, message }) {
  const author = !isGroup(who) && authorOf(item, message);
  if (!author) return null;
  if (author !== who) return author;
  const to = receiverOf(message);
  if (to === who) return null;
  return message.team ? `@${message.team}` : to;
}

// The same message in the chat of the other side.
function acrossOf(who, entry) {
  const other = partnerOf(who, entry);
  const there = other && entriesOf(other).findLast(({ copies }) => copies.some(({ key }) => entry.copies.some((copy) => copy.key === key)));
  return there ? [other, there.key] : null;
}

const seeAcross = ([other, key]) => {
  openConversation(other);
  jumpTo(key);
};
const acrossWords = ([other]) => `See it in the chat of ${isGroup(other) ? other : nameIn(other)}`;

// Which way it went, who wrote it and to whom, and the way to the other chat.
function betweenHead(who, entry, other, author, look) {
  const { message } = entry;
  const across = acrossOf(who, entry);
  const to = author !== who ? (message.team ? `@${message.team}` : who) : other;
  const words = author !== who ? 'From another agent' : isGroup(other) ? 'To several agents' : 'To another agent';
  return [
    h('div', { key: 'way', class: 'line between-way' }, badge('ARROWS_LEFT_RIGHT', words, 'plain'), h('span', { class: 'faint grow cut' }, `in ${state.status.room}`),
      across && iconButton('CHAT_TEXT', acrossWords(across), () => seeAcross(across), { small: true })),
    h('div', { key: 'names', class: 'line wraps message-title' },
      h('span', { class: `line ${look.paint}` }, whoIcon(look), h('h2', { class: 'cut medium small who-name', 'data-tip': author }, titleOf(author)), authorPlace(author, null), ownerMark(look)),
      h('span', { class: 'line route' }, icon('CARET_RIGHT', 14), toMark(to))),
  ];
}

// Fewer messages than this stay as they are, and the last ones of an exchange stay open.
const LEAST_FOLDED = 5;
const LEFT_OPEN = 2;

// By the key of each message that can be folded away: its exchange. What waits for the
// Human, what is new, and what came since the chat was opened never is.
function exchangesOf(who, entries) {
  const found = new Map();
  if (isGroup(who)) return found;
  const waits = ({ copies }) => openApprovals().some((item) => copies.some(({ key }) => key === idOf(item.id)));
  const unread = unreadOf(who, entries)[0]?.key;
  const stop = entries.findIndex(({ key, item }) => key === talk.fresh.first || key === unread || item.timestamp.millis > talk.until);
  const end = stop < 0 ? entries.length : stop;
  for (let from = 0; from < end;) {
    const other = !waits(entries[from]) && partnerOf(who, entries[from]);
    let until = from + 1;
    while (other && until < end && !waits(entries[until]) && partnerOf(who, entries[until]) === other) until += 1;
    if (other && until - from >= LEAST_FOLDED) {
      const keys = entries.slice(from, until - LEFT_OPEN).map(({ key }) => key);
      const one = { other, keys, isOpen: keys.some((key) => talk.spread.has(key)) };
      for (const key of keys) found.set(key, one);
    }
    from = until;
  }
  return found;
}

function exchangeLine({ other, keys, isOpen }, steps) {
  const turn = () => {
    if (isOpen) keys.forEach((key) => talk.spread.delete(key));
    else talk.spread.add(keys[0]);
    holdChat();
    draw();
  };
  const words = `${plural(keys.length, 'earlier message', 'earlier messages')} with ${isGroup(other) ? other : nameIn(other)}${steps && !isOpen ? `, ${plural(steps, 'step', 'steps')}` : ''}`;
  return h('div', { key: `exchange ${keys[0]}`, class: `fold exchange ${isOpen ? 'open' : ''}`, 'data-message': '' },
    h('button', { type: 'button', class: 'fold-line', 'aria-expanded': String(isOpen), onclick: turn }, h('span', { class: 'caret' }), icon('ARROWS_LEFT_RIGHT', 14), h('span', { class: 'cut small' }, words)));
}
