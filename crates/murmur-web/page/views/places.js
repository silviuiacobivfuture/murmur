// The room that is shown: its name and the menu of rooms in the navigation.

const elsewhereName = (count) => (count ? `Choose a room, ${count} waiting in others` : 'Choose a room');

const toggleRooms = () => toggleMenu({
  id: 'rooms', label: 'Rooms', options: rooms().map((room) => [room.id, room.name, summaryOf(room), null, whyNotGo(room.id)]), current: here.id, choose: switchRoom,
});
const opensRooms = () => ({ id: 'rooms', 'aria-haspopup': 'menu', 'aria-expanded': String(isMenuOpen('rooms')) });

const roomMenu = (glyph, count) => iconButton(glyph, elsewhereName(count), toggleRooms, opensRooms());

// On a phone the name of the room itself opens the menu.
const roomButton = (name) => (rooms().length < 2
  ? button(name, () => openRoom(), { class: 'room-name', 'aria-label': `${name}. Open its page` })
  : button(name, toggleRooms, { icon: 'CARET_UP_DOWN', class: 'room-name', ...opensRooms(), 'aria-label': `${name}. ${elsewhereName(waitingElsewhere())}` }));

// Names the room at the top of the navigation. With several of them it is a
// menu to choose from.
function roomTitle() {
  const name = (state.status && state.status.room) || 'murmur';
  const mark = markOf(shownIn(state.status));
  const count = waitingElsewhere();
  return h('div', { class: 'room' },
    line(button(name, () => openRoom(), { look: 'bare', class: 'name room-open', tip: `${name}. Open its page`, 'aria-label': `${name}. Open its page` }),
      rooms().length > 1 && roomMenu('CARET_UP_DOWN', count)),
    mark && h('p', { key: 'mark', class: 'small medium guest', 'data-tip': mark }, mark),
    count > 0 && h('div', { key: 'elsewhere', class: 'line' }, badge('BELL_RINGING', `${count} in other rooms`, 'warn')),
    connection());
}

// The menu where only icons fit. With one room there is nothing to choose.
function smallRooms() {
  const count = waitingElsewhere();
  if (rooms().length < 2) return null;
  return h('div', { class: 'rooms' }, roomMenu('CARET_UP_DOWN', count),
    count > 0 && h('span', { class: 'count urgent' }, Math.min(count, 99)));
}

// Says above a view whose room it is, where the navigation has no room.
function roomLine() {
  const mark = markOf(shownIn(state.status));
  return mark && h('div', { key: 'whose', class: 'line whose' }, badge('USER', `${state.status.room} ${mark}`, 'guest'));
}

// The other machines do not say in which rooms they are.
const inRooms = () => `In rooms: ${oneLine(rooms().map(({ name }) => name).join(', '), 200)}`;

// Opens the dialog that uses the code of an invitation.
const acceptButton = () => button('Accept an invitation', () => openWithPin(acceptEdit()), {
  icon: 'SIGN_IN', blocked: blocked(),
});

// Why rooms cannot be managed from here, and where they can. As in `rooms.rs`.
function whyNotManage() {
  const page = rooms().find((room) => room.has_page);
  const isSafe = page && !page.is_shown && page.pin_set !== undefined ? page.pin_set : state.status.pin_set;
  return blocked() || (isSafe || state.isHere ? null
    : `Only on ${thisMachine()} itself, as long as ${page ? page.name : 'this room'} has no PIN`);
}
