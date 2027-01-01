// What an owner sees of a room that they shared: the line on top of every view, and the
// question before the access of somebody ends.

const isGivenNow = ({ until }) => !until || until > now();
const givenIn = (room) => ((shares.rooms.get(room) || {}).given || []).filter(isGivenNow);
const givenHere = () => givenIn(here.id || '');
const givenTo = (name) => givenHere().find(({ human }) => human === name);

const timeOf = ({ until }) => (until ? leftOf(until, now()) : 'until you end it');

// More would take the place of what the Human came for.
const MAX_LINES = 2;
function ownerLine() {
  // The Inbox has all rooms, and every other view only the shown one.
  const places = state.view === 'Home' ? [...shares.rooms.keys()] : [here.id || ''];
  const all = places.flatMap((room) => givenIn(room).map((share) => ({ share, room })));
  if (!all.length || state.view === 'Shared') return null;
  const isNamed = state.view === 'Home' && rooms().length > 1;
  const shown = all.length > MAX_LINES ? all.slice(0, MAX_LINES - 1) : all;
  const left = all.length - shown.length;
  return h('div', { key: 'owner line', class: 'shared-line', role: 'region', 'aria-label': 'Who has access to this room' }, sign(), h('div', { class: 'grow lines' },
    shown.map(({ share, room }) => h('div', { key: `${room} ${share.human}`, class: 'line' },
      h('p', { class: 'grow wrapped' }, `${personOf(share.human)} ${MAY[share.level]}${isNamed ? ` in ${nameOfRoom(room)}` : ''}, ${timeOf(share)}`),
      endButton(share, room, 'End now'))),
    left > 0 && h('div', { key: 'others', class: 'line' }, h('p', { class: 'grow wrapped' }, `${left} more have access`), button('Show all', () => openRoom(all.at(-1).room || here.id, 'people')))));
}

const endButton = (share, room, label) => button(label, () => openOverlay(endAccess(share, room)), {
  'aria-label': `End the access of ${personOf(share.human)}`, blocked: blocked() || (share.human ? null : 'This person has no name yet'),
});

function endAccess({ human, machines: names_ }, room) {
  const off = room === (here.id || '') ? machines().filter(({ name, online }) => names_.includes(name) && !online).map(({ name }) => name) : [];
  return askChange({
    title: `End the access of ${human}?`, yes: 'End access now', isDanger: true,
    effects: { title: 'It counts at once:', lines: [
      `${human} stays in the room with “Own agents only”`,
      `What ${human} read or sent cannot be taken back`,
      'Work that an agent began goes on. To stop it, stop the agent',
      off.length > 0 && `${off.join(' and ')} is offline and learns it when it is back. Until then it answers nobody`,
      'To give access again, you need your password',
    ].filter(Boolean) },
    run: () => act({ kind: 'end-access', path: 'asks/share', room, body: { ask: 'end', with: human } }),
  });
}

// For the closed part of the page of a room.
const sharedWords = () => givenHere().map(({ human, level }) => `${personOf(human)} ${MAY[level]}`).join(' · ');
