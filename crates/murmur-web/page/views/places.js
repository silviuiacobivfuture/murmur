// The rooms of this machine: the name and menu in the navigation, and the list
// in the settings.

const elsewhereName = (count) => (count ? `Choose a room, ${count} waiting in others` : 'Choose a room');

const ALL_ROOMS = 'all';
const toggleRooms = () => toggleMenu({
  id: 'rooms', label: 'Rooms', options: [...rooms().map((room) => [room.id, room.name, summaryOf(room), null, whyNotGo(room.id)]), [ALL_ROOMS, 'All rooms', 'Create, join or change one', 'STACK']],
  current: here.id, choose: (id) => (id === ALL_ROOMS ? openView('Rooms') : switchRoom(id)),
});
const opensRooms = () => ({ id: 'rooms', 'aria-haspopup': 'menu', 'aria-expanded': String(isMenuOpen('rooms')) });

const roomMenu = (glyph, count) => iconButton(glyph, elsewhereName(count), toggleRooms, opensRooms());

// On a phone the name of the room itself opens the menu.
const roomButton = (name) => (rooms().length < 2
  ? button(name, () => openView('Rooms'), { class: 'room-name', 'aria-label': `${name}. Open its settings` })
  : button(name, toggleRooms, { icon: 'CARET_UP_DOWN', class: 'room-name', ...opensRooms(), 'aria-label': `${name}. ${elsewhereName(waitingElsewhere())}` }));

// Names the room at the top of the navigation. With several of them it is a
// menu to choose from.
function roomTitle() {
  const name = (state.status && state.status.room) || 'murmur';
  const mark = markOf(shownIn(state.status));
  const count = waitingElsewhere();
  return h('div', { class: 'room' },
    line(button(name, () => openView('Rooms'), { look: 'bare', class: 'name room-open', tip: `${name}: all rooms and their settings`, 'aria-label': `${name}. All rooms` }),
      rooms().length > 1 && roomMenu('CARET_UP_DOWN', count)),
    mark && h('p', { key: 'mark', class: 'small medium guest', 'data-tip': mark }, mark),
    count > 0 && h('div', { key: 'elsewhere', class: 'line' }, badge('BELL_RINGING', `${count} in other rooms`, 'warn')),
    connection());
}

// The same where only icons fit.
function smallRooms() {
  const count = waitingElsewhere();
  if (rooms().length < 2) return h('div', { class: 'rooms' }, iconButton('STACK', 'Rooms', () => openView('Rooms')));
  return h('div', { class: 'rooms' }, roomMenu('STACK', count),
    count > 0 && h('span', { class: 'count urgent' }, Math.min(count, 99)));
}

// Says above a view whose room it is, where the navigation has no room.
function roomLine() {
  const mark = markOf(shownIn(state.status));
  return mark && h('div', { key: 'whose', class: 'line whose' }, badge('USER', `${state.status.room} ${mark}`, 'guest'));
}

// The other machines do not say in which rooms they are.
const inRooms = () => `In rooms: ${oneLine(rooms().map(({ name }) => name).join(', '), 200)}`;

const placeSettings = () => card({ key: 'rooms' }, rooms().map((room) => h('div', { key: room.id, class: 'line' }, icon('STACK', 18),
  grow(word(room.name, 'medium'), markOf(room) && word(markOf(room), 'small guest'), faint(onlineOf(room))),
  button('Open', () => openRoom(room.id), { 'aria-label': `Open the room ${room.name}`, blocked: whyNotGo(room.id) }))),
line(button('All rooms', () => openView('Rooms'), { icon: 'STACK' })),
note('An agent moves to another room with `/murmur move` in its Claude Code session.'));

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
