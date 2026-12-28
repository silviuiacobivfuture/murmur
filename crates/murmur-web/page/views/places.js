// The rooms of this machine: the menu in the navigation, and the list in the
// settings.

const elsewhereName = (count) => (count ? `Choose a room, ${count} waiting in others` : 'Choose a room');

const toggleRooms = () => toggleMenu({
  id: 'rooms', label: 'Rooms', options: rooms().map((room) => [room.id, room.name, summaryOf(room)]),
  current: here.id, choose: switchRoom, why: mustStay,
});
const opensRooms = () => ({ id: 'rooms', 'aria-haspopup': 'menu', 'aria-expanded': String(isMenuOpen('rooms')) });

const roomMenu = (glyph, count) => iconButton(glyph, elsewhereName(count), toggleRooms, opensRooms());

// On a phone the name of the room itself opens the menu.
const roomButton = (name) => button(name, toggleRooms, {
  icon: 'CARET_UP_DOWN', class: 'room-name', ...opensRooms(), 'aria-label': `${name}. ${elsewhereName(waitingElsewhere())}`,
});

// Names the room at the top of the navigation. With several of them it is a
// menu to choose from.
function roomTitle() {
  const name = (state.status && state.status.room) || 'murmur';
  const mark = markOf(shownIn(state.status));
  const count = waitingElsewhere();
  return h('div', { class: 'room' },
    rooms().length < 2
      ? h('p', { class: 'cut name', 'data-tip': 'Your room' }, name)
      : line(h('p', { class: 'cut name grow', 'data-tip': name }, name), roomMenu('CARET_UP_DOWN', count)),
    mark && h('p', { key: 'mark', class: 'small medium guest', 'data-tip': mark }, mark),
    count > 0 && h('div', { key: 'elsewhere', class: 'line' }, badge('BELL_RINGING', `${count} in other rooms`, 'warn')),
    connection());
}

// The same where only icons fit.
function smallRooms() {
  if (rooms().length < 2) return null;
  const count = waitingElsewhere();
  return h('div', { class: 'rooms' }, roomMenu('STACK', count),
    count > 0 && h('span', { class: 'count urgent' }, Math.min(count, 99)));
}

// Says above a view whose room it is, where the navigation has no room.
function roomLine() {
  const mark = markOf(shownIn(state.status));
  return mark && h('div', { key: 'whose', class: 'line whose' }, badge('USER', `${state.status.room} ${mark}`, 'guest'));
}

const placeSettings = () => card({ key: 'rooms' },
  rooms().map((room) => [placeLine(room), h('div', { key: `line ${room.id}`, class: 'divider' })]),
  line(acceptButton()),
  note('To create a room or join one of your own, run `murmur room` in a terminal. An agent moves to another room with `/murmur move` in its Claude Code session.'));

function placeLine(room) {
  const mark = markOf(room);
  const agents = room.agents.length ? `Agents here: ${oneLine(room.agents.join(', '), 200)}` : 'No agents of this machine take part';
  return h('div', { key: room.id, class: 'lines place' },
    h('div', { class: 'line' }, icon('STACK', 18),
      grow(word(room.name, 'medium'), mark ? badge('USER', mark, 'guest') : faint('yours')),
      room.waiting > 0 && !room.is_shown && h('span', { class: 'roomy' }, badge('BELL_RINGING', `${room.waiting} waiting`, 'warn')),
      room.is_shown
        ? badge('CHECK', 'Shown', 'good')
        : button('Show', () => switchRoom(room.id), {
          'aria-label': `Show the room ${room.name}`, blocked: mustStay(),
        })),
    faint(`${onlineOf(room)} · ${agents}`));
}

// Opens the dialog that uses the code of an invitation.
const acceptButton = () => button('Accept an invitation', () => openWithPin(acceptEdit()), {
  icon: 'SIGN_IN', blocked: blocked(),
});
