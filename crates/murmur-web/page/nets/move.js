// Moves a room to another net. First what it does, for each machine. Then the yes with the
// password, and how far it is.

// `room` is its ID, or null for a move that is taken back.
function moveSheet(more) {
  return { kind: 'net-move', view: moveView, isSheet: true, room: null, net: null, stay: [], preview: null, started: false, password: '', failure: null, waiting: false, ...more };
}

function openMove(room, net) {
  const sheet = moveSheet({ room, net });
  openOverlay(sheet);
  lookAhead(sheet);
}
const openBack = () => openOverlay(moveSheet({ net: nets.list.moving.back }));

async function lookAhead(sheet) {
  Object.assign(sheet, { waiting: true, failure: null });
  draw();
  const { stay } = sheet;
  try {
    const preview = await call('asks/login', { ask: 'net_preview', room: sheet.room, net: sheet.net, stay }, 80000);
    // Another choice may have been made meanwhile.
    if (sheet.stay === stay) sheet.preview = preview;
  } catch (failure) {
    if (sheet.stay === stay) Object.assign(sheet, { failure, preview: null });
  }
  if (sheet.stay === stay) sheet.waiting = false;
  draw();
}

function leaveOut(sheet, name) {
  sheet.stay = sheet.stay.includes(name) ? sheet.stay.filter((one) => one !== name) : [...sheet.stay, name];
  lookAhead(sheet);
}

async function startMove(sheet) {
  const { password, preview, room, net, stay } = sheet;
  Object.assign(sheet, { password: '', failure: null, waiting: true });
  draw();
  const change = room ? { change: 'move_room', room: preview.id, net, stay, mark: preview.mark } : { change: 'move_back' };
  try {
    await call('nets', { change, password }, 60000);
    Object.assign(sheet, { started: true, waiting: false });
    await loadList();
    loadNets();
  } catch (failure) {
    // The answer can be lost while the computer switches.
    Object.assign(sheet, { failure: failure === OFFLINE ? NET_GONE : failure, waiting: false });
    if (failure.code === 'net.preview_old') lookAhead(sheet).then(() => { sheet.failure = failure; draw(); });
    else wantFocus('net-password');
  }
  draw();
}

function fateOf(sheet, machine) {
  const { name, is_this: isThis, human, agents, fate, loses, seen } = machine;
  const about = fateAbout(fate, sheet.net);
  const isOut = sheet.stay.includes(name);
  return h('div', { key: name, class: 'lines' },
    h('div', { class: 'line wraps' },
      grow(word(`${name}${isThis ? ' (this machine)' : ''}${human ? ` (of ${human})` : ''}`, 'medium'),
        badge(COMES.includes(fate) ? 'CHECK_CIRCLE' : 'WARNING', fateWords(fate), COMES.includes(fate) ? 'good' : 'warn')),
      !isThis && (isOut || fate === 'moves') && button(isOut ? 'Take it along' : 'Leave it out', () => leaveOut(sheet, name), {
        small: true, blocked: sheet.waiting ? 'Working on it' : null, 'aria-label': `${isOut ? 'Take along' : 'Leave out'} ${name}`,
      })),
    note(agents.length ? `Agents: ${agents.join(', ')}` : 'No agents'),
    loses.length > 0 && note(`It cannot reach these rooms then: ${loses.join(', ')}`),
    seen && note(`Seen ${when(seen)}`),
    about && note(about));
}

function moveView(sheet) {
  const { preview, room, net, failure, waiting, started } = sheet;
  const { moving } = nets.list || {};
  if (started && moving) {
    return [overlayTitle(moveTitle(moving)), h('div', { role: 'status', class: 'lines' }, moveSteps(moving)),
      h('div', { class: 'line ends' }, button('Close', closeOverlay, { look: 'primary' }))];
  }
  const isBack = !room;
  const cannot = preview && preview.blocked;
  let missing = null;
  if (waiting) missing = 'Working on it';
  else if (!isBack && !preview) missing = 'murmur does not know yet what it does';
  else if (cannot) missing = cannot.message;
  else if (!sheet.password) missing = 'Enter your murmur password first';
  const reason = blocked() || missing;
  sheet.submit = () => { if (!reason) startMove(sheet); };
  const title = isBack ? `Take the room back to ${net}?` : `Move ${preview ? preview.room : 'the room'} to ${net}?`;
  return [
    overlayTitle(title),
    isBack && note('The machines that moved go back with the room. Their connections end for a moment.'),
    !isBack && !preview && waiting && note('Looking at your machines'),
    preview && [
      preview.from && note(`The room is on ${preview.from} now. Nothing changes before you say yes.`),
      preview.machines.map((machine) => fateOf(sheet, machine)),
      moveWarnings(preview).map(note),
      cannot && h('div', { key: 'blocked', role: 'alert' }, failureLines(cannot)),
    ],
    (isBack || (preview && !cannot)) && field('net-password', 'Murmur password', sheet.password, (value) => { sheet.password = value; }, { type: 'password', autocomplete: 'off' }),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    overlayButtons(
      !isBack && !preview && !waiting && button('Try again', () => lookAhead(sheet)),
      button(isBack ? 'Take it back' : 'Move room', sheet.submit, { look: 'primary', blocked: reason })),
  ];
}
