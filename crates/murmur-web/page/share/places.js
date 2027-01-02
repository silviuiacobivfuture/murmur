// Where borrowed rooms are shown among those of the Human: in Rooms, Chats and the Inbox.

const sharedCount = () => borrowed().filter((one) => mayAnswer(one)).reduce((sum, one) => sum + itemsOf(one).filter(({ item }) => !cardsOf(one.key).answered.has(idOf(item.id))).length, 0);

// `isPage`: in the list of rooms there is more room for it.
function sharedRows(isPage = false) {
  const all = borrowed();
  if (!all.length) return null;
  const list = h('div', { class: 'block rows' }, all.map((one) => {
    const agents = agentsOfShared(one).length;
    const waits = itemsOf(one).length;
    const where = one.machines.map(({ machine }) => machine).join(', ');
    const about = one.is === 'ended' ? 'Access ended' : one.is === 'away' ? `${where || 'Its machine'} cannot be reached now` : stateOfShare(one);
    const more = [`room ${one.room_name}`, agents > 0 && plural(agents, 'agent', 'agents'), waits > 0 && `${waits} waiting`].filter(Boolean).join(' · ');
    return row({ key: one.key, height: null, bleed: true, leads: true, 'data-item': '', class: 'row bleed shared-row', name: `Open the ${roomTitleOf(one)}, ${about}, ${more}` }, () => openShared(one.key),
      sign(20), h('span', { class: 'lines grow' }, word(roomTitleOf(one), 'medium shared'), h('span', { class: 'small soft two-lines' }, about), h('span', { class: 'small soft two-lines' }, more)));
  }));
  return isPage ? section('shared', 'In shared rooms', null, note('Somebody else gave you access to their agents for a time.'), list)
    : h('section', { key: 'shared', class: 'shared-places', 'aria-label': 'In shared rooms' }, h('h2', { class: 'small soft medium' }, 'In shared rooms'), list);
}

// Cards of all borrowed rooms, apart from what waits for the Human's own agents.
const FIRST_SHARED = 5;
function inboxPart() {
  const all = borrowed();
  const entries = all.flatMap((one) => itemsOf(one).map((entry) => [one, entry]));
  const kept = all.flatMap(keptTexts);
  const ended = all.filter((one) => one.is === 'ended');
  const yes = all.map(ownersYes).filter(Boolean);
  if (!entries.length && !kept.length && !ended.length && !yes.length) return null;
  const shown = entries.slice(0, FIRST_SHARED + (shares.more || 0));
  const isOne = new Set(entries.map(([one]) => one.key)).size < 2;
  const about = entries.length ? (isOne ? stateOfShare(entries[0][0]) : 'Agents of other people. Each card says whose it is.') : null;
  return h('section', { key: 'in shared rooms', class: 'section group-shared', 'aria-label': 'In shared rooms' },
    h('div', { class: 'line top part group-head' }, sign(20), h('div', { class: 'lines grow' },
      h('div', { class: 'line' }, h('h2', { class: 'cut heading shared' }, 'In shared rooms'), entries.length > 0 && h('span', { class: 'count' }, entries.length)),
      about && h('p', { class: 'small soft' }, isOne ? `${roomTitleOf(entries[0][0])}. ${about}` : about))),
    ended.map((one) => h('div', { key: `ended ${one.key}`, class: 'line wraps' }, icon('LOCK', 18, 'shared'), h('div', { class: 'lines grow' }, word(`Access to the room of ${personOf(one.human)} ended`, 'medium wrapped'), h('span', { class: 'small soft' }, `room ${one.room_name}`)),
      button('Look at it', () => openShared(one.key)), button('OK', () => leaveShare(one), { 'aria-label': `OK, access to the room of ${personOf(one.human)} ended`, blocked: textsOf(one).length ? 'Discard your text first. You can copy it before' : null }))),
    kept, yes,
    shown.length > 0 && h('div', { key: 'cards', class: 'home-cards' }, shown.map(([one, entry]) => sharedCard(one, entry))),
    entries.length > shown.length && button(`Show ${entries.length - shown.length} more`, () => {
      shares.more = (shares.more || 0) + 10;
      draw();
    }));
}
