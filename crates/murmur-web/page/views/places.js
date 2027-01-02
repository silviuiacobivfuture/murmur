// The room that is shown: its name and the menu of rooms in the navigation.

const elsewhereName = (count) => (count ? `Choose a room, ${count} waiting in others` : 'Choose a room');

const toggleRooms = () => toggleMenu({
  id: 'rooms', label: 'Rooms', options: rooms().map((room) => [room.id, room.name, summaryOf(room), null, whyNotGo(room.id)]), current: here.id, choose: switchRoom,
});
const opensRooms = () => ({ id: 'rooms', 'aria-haspopup': 'menu', 'aria-expanded': String(isMenuOpen('rooms')) });

// Names the room at the top of the navigation, and leads to its page. With several
// there is also a menu to choose from.
function roomTitle() {
  const name = (state.status && state.status.room) || 'murmur';
  const mark = markOf(shownIn(state.status));
  const count = waitingElsewhere();
  return h('div', { class: 'room' },
    line(h('div', { class: 'line grow' }, button(name, () => openRoom(), { look: 'bare', class: 'button name room-open', tip: `${name}. Open its page`, 'aria-label': `${name}. Open its page` })),
      state.status && state.status.room && iconButton('PLUS', `New agent in ${name}`, () => startAgent(), { id: 'room-start', blocked: blocked() }),
      rooms().length > 1 && iconButton('CARET_UP_DOWN', elsewhereName(count), toggleRooms, opensRooms())),
    mark && h('p', { key: 'mark', class: 'small medium guest', 'data-tip': mark }, mark),
    count > 0 && h('div', { key: 'elsewhere', class: 'line' }, badge('BELL_RINGING', `${count} in other rooms`, 'warn')),
    servedBy(), connection());
}

// The title of Home where the navigation is at the bottom: the room itself, with
// the menu of rooms if there are several.
function roomChoice() {
  const { room } = state.status;
  const has = rooms().length > 1;
  return h('button', {
    type: 'button', class: 'room-choice line', ...(has ? opensRooms() : {}), 'aria-label': has ? `${room}. ${elsewhereName(waitingElsewhere())}` : `${room}. Open its page`, onclick: has ? toggleRooms : () => openRoom(),
  }, h('span', { class: 'cut' }, room), has && icon('CARET_UP_DOWN', 20));
}

// Said only while it is not as it should be.
const connection = () => state.connection !== 'online' && h('p', { class: `connection ${state.connection === 'offline' ? 'bad' : ''}` },
  icon(state.connection === 'offline' ? 'PLUGS' : 'HOURGLASS', 14, 'own'), state.connection === 'offline' ? 'Disconnected' : 'Connecting');

// The other machines do not say in which rooms they are.
const inRooms = () => `In rooms: ${oneLine(rooms().map(({ name }) => name).join(', '), 200)}`;

// Opens the dialog that uses the code of an invitation.
const acceptButton = () => button('Accept an invitation', () => withScript(sheets, ({ acceptEdit }) => openWithPin(acceptEdit())), {
  icon: 'SIGN_IN', blocked: blocked(),
});

// Why rooms cannot be managed from here, and where they can. As in `rooms.rs`.
function whyNotManage() {
  const page = rooms().find((room) => room.has_page);
  const isSafe = page && !page.is_shown && page.pin_set !== undefined ? page.pin_set : state.status.pin_set;
  return blocked() || (isSafe || state.isHere ? null
    : `Only on ${thisMachine()} itself, as long as ${page ? page.name : 'this room'} has no PIN`);
}
