// This machine comes to the others of the Human, and into their rooms.

function findFields(sheet) {
  const { address: typed, machine, humans, chosen, silent } = sheet;
  const text = (key, name, options) => checkedField(`own-${key}`, name, sheet[key], (value) => { sheet[key] = value; }, options);
  return [
    note('This machine then takes your password from them, and can come into their rooms.'),
    h('div', { key: 'found', class: 'lines', role: 'group', 'aria-label': 'Machines that were found' },
      !humans ? faint('Looking for your other machines') : !humans.length && note('murmur found no other machine of yours. It must be on, have a password, and be in the same tailnet.'),
      (humans || []).map((human) => {
        const isChosen = human === chosen && !typed.trim();
        return row({ key: hex(human.group), height: 44, selected: isChosen, 'aria-pressed': String(isChosen) }, () => {
          Object.assign(sheet, { chosen: human, address: '' });
          draw();
        }, icon('DESKTOP', 18), word(human.machines.join(', '), 'medium'));
      }),
      humans && silent > 0 && note(`${plural(silent, 'computer', 'computers')} did not answer.`),
      humans && lookAgain(() => findHumans(sheet))),
    text('address', 'Or the address of one of your machines', { hint: '100.64.0.7', wrong: typed.trim() && !throughOf(typed) ? { what: 'This is no address', why: 'It looks like 100.64.0.7. `tailscale ip` on that machine shows it.' } : null }),
    text('machine', 'Name of this machine', { wrong: machine.trim() ? wrongName('machine', machine) : null }),
    hasPassword() && secretField(sheet, 'current', 'Murmur password of this machine now'),
    secretField(sheet, 'password', 'Murmur password of the other machines'),
  ];
}

const lookAgain = (run) => line(button('Look again', run, { icon: 'ARROWS_CLOCKWISE', small: true }));

function roomFields(sheet) {
  const { rooms: all } = sheet;
  if (!all) return faint('Looking for your rooms');
  return [
    note(all.length ? 'In a room, this machine gets its messages, and its agents can take part.' : 'Your other machines are in no room, or are off now.'),
    all.map((room) => ownRoomLine(sheet, room)),
    lookAgain(() => findOwnRooms(sheet)),
    all.some(isOpenRoom) && secretField(sheet, 'password', 'Murmur password'),
  ];
}

function ownRoomLine({ wanted }, room) {
  const { name, machines: on, state: now, is_own: isOwn } = room;
  const id = hex(room.id);
  const shown = (...mark) => h('div', { class: 'line' }, word(name, 'medium'), badge(...mark));
  if (now === 'here') return h('div', { key: id }, shown('CHECK', 'This machine is in it', 'good'));
  if (now.waits) return h('div', { key: id, class: 'lines' }, shown('CLOCK', 'Comes in by itself', 'warn'), note(`Its machines are off now. murmur tries it until ${exact(now.waits.until)}.`));
  return h('div', { key: id, class: 'lines' },
    h('label', { class: 'offer' }, h('input', {
      id: `own-room-${id}`, type: 'checkbox', checked: wanted.has(id), onchange: (event) => {
        if (event.target.checked) wanted.add(id);
        else wanted.delete(id);
        draw();
      },
    }), h('span', null, `${name}, on ${on.join(', ')}`)),
    now === 'away' && note('Its machines are off now. This one comes in once one of them is on, in the next 24 hours.'),
    now === 'open' && !isOwn && note('Somebody invited you to it.'),
    now.failed && failureLines(now.failed));
}
