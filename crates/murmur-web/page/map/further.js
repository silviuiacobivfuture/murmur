// The rooms of this Human that the machine of an agent does not serve yet. It gets into
// one as a part of the move: with the password, and while a machine of that room is on.

// `further` of the sheet is null while murmur looks, and then a list.
async function findFurther(sheet) {
  sheet.further = null;
  try {
    const { rooms: all } = await call('asks/login', { ask: 'rooms' });
    const known = new Set(rooms().map(({ id }) => id));
    sheet.further = all.filter((one) => one.is_own && !known.has(hex(one.id))).map((one) => ({
      id: hex(one.id), bytes: one.id, name: one.name, is_own: true, on: one.machines, state: one.state, isFurther: true,
    }));
  } catch (failure) {
    Object.assign(sheet, { further: [], missed: failure });
  }
  draw();
}

const furtherWords = ({ on, state: now }) => (now.waits ? 'murmur brings this machine in once one of its machines is on'
  : `On ${on.join(', ')}${now === 'away' ? ', off now' : ''}`);

// The machine first, and then the agent. If nobody of the room is on, murmur tries it
// for 24 hours, and the agent stays where it is.
async function enterFirst(sheet, room, then) {
  const { password } = sheet;
  Object.assign(sheet, { failure: null, waiting: true, password: '' });
  draw();
  try {
    const { rooms: all } = await call('asks/login', { ask: 'enter', rooms: [room.bytes], password }, 90000);
    const now = (all.find(({ id }) => hex(id) === room.id) || {}).state;
    if (now && now.failed) sheet.failure = now.failed;
    else if (now === 'here') await load();
    else room.state = now || room.state;
    sheet.waiting = false;
    const entered = rooms().find(({ id }) => id === room.id);
    // Whoever closed the sheet in the meantime did not say yes to the move.
    if (entered && state.overlay === sheet) return then(entered);
  } catch (failure) {
    Object.assign(sheet, { failure, waiting: false });
  }
  return draw();
}
