// What is typed to set a machine: names, passwords, numbers. It is held only while this
// is open.

const SHORTEST_THERE = 10;
const afarEdit = (machine, what, more = {}) => {
  const { old = {} } = more;
  const values = {
    history: () => [`${old.messages ?? ''}`, `${old.clips ?? ''}`], files: () => [`${old.space / 1e9}`, `${old.automatic / 1e6}`], rename: () => [more.room.name], bring: () => [machine.name], port: () => [`${old}`], keys: () => KEY_NAMES.map(([action]) => (old.find((one) => one.action === action) || { keys: '' }).keys),
  }[what];
  return { kind: 'afar', view: afarView, machine: hex(machine.id), what, values: [...(values ? values() : []), '', '', ''].slice(0, 4), failure: null, waiting: false, ...more };
};

// Each has a title, what it means, its fields as [name, is secret], and `make`, which
// gives what is sent, or what is still missing as a text.
// The actions of the hotkeys, with what each does.
const KEY_NAMES = [['copy', 'Copy'], ['add', 'Add files'], ['paste', 'Paste'], ['window', 'Open murmur']];
const nameOr = (text) => (/^[a-z0-9]+(-[a-z0-9]+)*$/.test(text.trim()) ? null : 'Enter a name of small letters, digits and “-”');
const AFAR_FORMS = {
  create: ({ name }, { hasDefault }) => ({
    title: `New room on ${name}`, about: 'Your other machines and agents can join it with your murmur password.', yes: 'Create',
    fields: [['Name of the room'], ['Murmur password', true], ['PIN. Empty: none', true]],
    make: ([room, password, pin]) => nameOr(room) || (password.length < SHORTEST_THERE && !(hasDefault && !password) && `The password needs at least ${SHORTEST_THERE} characters`)
      || { change: { request: 'create_room', session: room.trim(), machine: name, password: password || null, another: true, ...(pin && { pin: { new: pin } }) }, done: 'Room created' },
  }),
  rename: (_, { room }) => ({
    title: `Rename the room ${room.name}`, about: 'It has the new name on all of its machines.', yes: 'Rename', fields: [['Name of the room']],
    make: ([to]) => nameOr(to) || (to.trim() === room.name && 'Nothing was changed') || { change: { request: 'arrange', ask: 'rename_room', name: to.trim() }, room: room.id, done: 'Room renamed' },
  }),
  bring: ({ name }, { room }) => ({
    title: `Add ${name} to ${room.name}`, about: `${name} is then in ${room.name} as well. Its other rooms stay.`, yes: 'Add', fields: [['Its name in that room'], ['Murmur password', true]],
    make: ([as, password]) => nameOr(as) || (!password && 'Enter the password first') || { bring: { into: room.id, name: as.trim(), password }, done: 'Added to the room' },
  }),
  default: (machine, { kept, isSet }) => ({
    title: `Default ${SHOWN_PIN[kept]} on ${machine.name}`, about: 'New rooms there can begin with it. Rooms that are there keep theirs.', yes: 'Change',
    fields: [[`New default ${SHOWN_PIN[kept]}`, true], [`New default ${SHOWN_PIN[kept]} again`, true], isSet && [proofName(machine, kept), true]].filter(Boolean),
    make: ([fresh, again, proof]) => (!fresh && `Enter the new default ${SHOWN_PIN[kept]}`) || (kept === 'password' && fresh.length < SHORTEST_THERE && `At least ${SHORTEST_THERE} characters`)
      || (fresh !== again && `The two ${SHOWN_PIN[kept]}s differ`) || (isSet && !proof && 'Enter the last field first') || keptChange(machine, kept, fresh, proof),
  }),
  remove: (machine, { kept }) => ({
    title: `Remove the default ${SHOWN_PIN[kept]} on ${machine.name}`, about: 'Rooms that are there keep theirs.', yes: 'Remove', fields: [[proofName(machine, kept), true]],
    make: ([proof]) => (!proof && 'Enter it first') || keptChange(machine, kept, null, proof),
  }),
  history: ({ name }, { old }) => ({
    title: `What ${name} keeps`, about: 'It deletes older history beyond these numbers, and that cannot be undone. An empty field keeps all of it.', yes: 'Change', fields: [['Newest messages per agent'], ['Newest clips']],
    make: (values) => {
      const [messages, clips] = values.map(limitOf);
      if (messages === undefined || clips === undefined) return 'Enter whole numbers';
      if (messages === (old.messages ?? null) && clips === (old.clips ?? null)) return 'Nothing was changed';
      return { change: { request: 'set_limits', limits: { messages, clips, bytes: old.bytes ?? null } }, done: 'Limits changed' };
    },
  }),
  files: ({ name }, { old }) => ({
    title: `Files on ${name}`, about: 'If the space is full, it deletes the oldest files from other machines. Larger files than the second number come when you ask for them. 0 means all of them.', yes: 'Change',
    fields: [['Space for files, in GB'], ['Largest file that comes by itself, in MB']],
    make: ([space, automatic]) => {
      const limits = { space: Math.round(Number(space) * 1e9), automatic: Math.round(Number(automatic) * 1e6) };
      if (!space.trim() || !automatic.trim() || !(limits.space >= 0) || !(limits.automatic >= 0) || !Number.isSafeInteger(limits.space + limits.automatic)) return 'Enter two numbers';
      return limits.space === old.space && limits.automatic === old.automatic ? 'Nothing was changed' : { change: { request: 'set_file_limits', limits }, done: 'Limits changed' };
    },
  }),
  terminal: ({ name }) => ({
    title: `Program for new agents on ${name}`, about: 'New agents start in a window of this program. Empty: murmur finds one.', yes: 'Change', fields: [['Program, such as kitty']],
    make: ([program]) => ({ change: localAsk('terminal', { program: program.trim() || null }), done: 'Program changed' }),
  }),
  port: ({ name }, { old }) => ({
    title: `Port of the SSH server on ${name}`, about: 'murmur looks for the SSH server at this port. It changes nothing in the server itself.', yes: 'Change', fields: [['Port']],
    make: ([typed]) => {
      const port = /^\d{1,5}$/.test(typed.trim()) ? Number(typed) : 0;
      if (port < 1 || port > 65535) return 'A port is a number from 1 to 65535';
      return port === old ? 'Nothing was changed' : { port, done: 'Port changed' };
    },
  }),
  keys: ({ name }, { old = [] }) => ({
    title: `Hotkeys on ${name}`, about: 'Write keys such as Super+Shift+C or F9. If the desktop uses them already, murmur says so and changes nothing. An empty field keeps its key. If all are empty, murmur chooses.', yes: 'Use these keys', fields: KEY_NAMES.map(([, label]) => [label]),
    make: (values) => {
      const typed = values.map((value) => value.trim());
      const used = typed.filter(Boolean).map((value) => value.toLowerCase().replace(/\s/g, ''));
      if (new Set(used).size < used.length) return 'These keys are used twice';
      if (KEY_NAMES.every(([action], index) => typed[index] === (old.find((one) => one.action === action) || { keys: '' }).keys)) return 'Nothing was changed';
      return { change: localAsk('install_keys', Object.fromEntries(KEY_NAMES.map(([action], index) => [action, typed[index] || null]))), done: 'Hotkeys changed' };
    },
  }),
  net: ({ name, is_this: isThis }, { net }) => ({
    title: `Move ${name} to ${net}?`, about: `All connections of ${name} end for a moment. If it cannot be reached there in 2 minutes, it goes back by itself.`, yes: 'Move', fields: isThis ? [['Murmur password', true]] : [],
    make: ([password]) => (isThis && !password && 'Enter your murmur password first') || { change: { request: 'change_nets', change: { change: 'use', net }, password }, sure: true, done: 'Network changed' },
  }),
};
const proofName = (machine, kept) => (machine.is_this ? `Default ${SHOWN_PIN[kept]} until now` : 'Murmur password');
// A machine that is asked from afar wants the murmur password, and not its own default.
const keptChange = (machine, kept, fresh, proof) => ({
  change: { request: 'defaults', ask: kept, new: fresh, current: machine.is_this ? proof || null : null }, password: machine.is_this ? null : proof || null, done: 'Defaults changed',
});

function afarView(edit) {
  const machine = machineById(edit.machine);
  if (!machine) return null;
  const { title, about, yes, fields, make } = AFAR_FORMS[edit.what](machine, edit);
  const made = make(edit.values);
  const reason = blocked() || (edit.waiting ? 'Asking the machine' : typeof made === 'string' ? made : null);
  edit.submit = () => {
    if (reason) return;
    const { change, bring, port, done, ...more } = made;
    if (port) setPort(machine, port, done, edit);
    else if (bring) actThere(machine, { ask: 'bring', machine: machine.name, ...bring }, done, edit, {});
    else setThere(machine, change, done, { ...more, sheet: edit });
  };
  return [
    overlayTitle(title),
    note(about),
    fields.map(([name, isSecret], index) => checkedField(`afar-${index}`, name, edit.values[index], (value) => { edit.values[index] = value; }, isSecret ? { type: 'password', autocomplete: 'off' } : {})),
    edit.failure && h('div', { key: 'failure', role: 'alert' }, failureLines(edit.failure)),
    overlayButtons(button(yes, edit.submit, { id: 'afar-yes', look: 'primary', blocked: reason })),
  ];
}
