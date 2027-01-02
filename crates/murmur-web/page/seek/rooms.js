// The same search in the other rooms of the Human: how much there is in each, and one
// press that opens the room with what was found.

// By room: { words, found: { items, tasks, next }, failure }. Without both it is asked now.
const others = { isOn: false, rooms: new Map() };
const otherRooms = () => rooms().filter(({ id }) => id !== here.id);

const scopePart = () => otherRooms().length > 0 && segmented('Where to look', [[false, null, 'This room'], [true, null, 'All rooms']], others.isOn, (isOn) => {
  others.isOn = isOn;
  draw();
});

async function lookIn(id, words) {
  const one = { words, found: null, failure: null };
  others.rooms.set(id, one);
  try {
    one.found = await call('asks/find', { ask: 'words', text: words, before: null, limit: 30 }, 25000, id);
  } catch (failure) {
    one.failure = failure;
  }
  draw();
}

// What there is in one room, in a few words, and a fix if it could not be looked at.
function foundIn({ found, failure }) {
  if (failure) return failure.code === LOCKED ? 'It is locked. Open it to enter its PIN.' : `${failure.message}. ${failure.fix}`;
  if (!found) return 'Looking';
  const { items, tasks, next } = found;
  const more = next ? ' There may be more further back.' : '';
  const parts = [tasks.length && plural(tasks.length, 'task', 'tasks'), items.length && plural(items.length, 'message, text or file', 'messages, texts and files')].filter(Boolean);
  return `${parts.join(' and ') || 'Nothing was found'}.${more}`;
}

function othersPart(words) {
  if (!others.isOn || words.length < 2) return null;
  const all = otherRooms();
  // The words are those that were looked for here, so that typing asks nothing.
  if (seek.asked === words) for (const { id } of all) if ((others.rooms.get(id) || {}).words !== words) lookIn(id, words);
  return section('other-rooms', 'In your other rooms', null, block({ class: 'rows' }, all.map(({ id, name }) => {
    const one = others.rooms.get(id) || {};
    return row({ key: `room ${id}`, height: null, bleed: true, leads: true }, () => {
      switchRoom(id);
      openSeek(words);
    }, icon('STACK', 20), h('span', { class: 'lines grow' }, word(name, 'medium'), h('span', { class: 'small soft' }, foundIn(one))));
  })));
}
