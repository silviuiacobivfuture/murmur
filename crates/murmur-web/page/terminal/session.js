// Terminals that are open: what each shows, and what is typed. The machine keeps one for
// a minute after nobody asks for it, so it goes on while the Human looks at something else.

const READ_WAIT = 20000;
const TYPED_MOST = 8000;
const terminals = new Map();

const hasTerminal = (id) => terminals.has(id) && !terminals.get(id).ended;

let sessions = 0;
const newTerminal = (id) => {
  sessions += 1;
  const session = { number: sessions, room: here.id, name: '', machine: id, id: null, user: '', screen: null, after: 0, typed: [], isSending: false, poll: null, size: [80, 24], locked: false, ended: false, failure: null, away: null, opening: false };
  session.screen = new Screen(80, 24, (text) => typeIn(session, text));
  return session;
};

const askTerminal = (session, act, patience = 45000, stop = null) => {
  // It stays with its room, whichever is shown. The machine can get another name.
  const machine = session.room === here.id && machineById(session.machine);
  if (machine) session.name = machine.name;
  return call('asks/ssh', { ask: 'terminal', machine: session.name, act }, patience, session.room, stop);
};

function openTerminal(machine) {
  const id = hex(machine.id);
  state.machine = id;
  if (!hasTerminal(id)) terminals.set(id, newTerminal(id));
  openView('Terminal');
  wantFocus('terminal-input');
}

// Once its place is known, so that the shell begins with the right size.
async function beginTerminal(session) {
  session.opening = true;
  const [columns, rows] = session.size;
  try {
    const { opened } = await askTerminal(session, { open: { columns, rows } });
    if (terminals.get(session.machine) !== session) {
      askTerminal({ ...session }, { close: { id: opened.id } }).catch(() => {});
      return;
    }
    Object.assign(session, { id: opened.id, user: opened.user, failure: null });
    followTerminal(session);
  } catch (failure) {
    session.failure = failure;
    if (failure.code === LOCKED) state.unlocked = false;
  }
  session.opening = false;
  draw();
}

async function followTerminal(session) {
  const poll = new AbortController();
  session.poll = poll;
  let wrong = 0;
  while (session.poll === poll && !session.ended) {
    try {
      const { said } = await askTerminal(session, { read: { id: session.id, after: session.after, wait_ms: session.away ? 0 : READ_WAIT } }, 45000, poll);
      if (session.poll !== poll) return;
      const isNews = session.away || session.locked !== said.locked || said.ended;
      Object.assign(session, { after: said.next, locked: said.locked, ended: said.ended, away: null });
      wrong = 0;
      if (said.text) session.screen.write(said.text);
      showScreen(session);
      if (isNews) draw();
      if (said.ended) say('The terminal is closed');
      // Programs that write much are read in larger pieces.
      await pause(said.text ? 25 : 200);
    } catch (failure) {
      if (session.poll !== poll) return;
      const isOver = failure.code === 'ssh.terminal_gone' || failure.code === 'ssh.not_allowed' || failure.code === 'room.unknown';
      if (isOver) Object.assign(session, { ended: true, failure });
      else session.away = failure;
      draw();
      wrong += 1;
      await pause(Math.min(1000 * wrong, 5000));
    }
  }
}

// Sent in the order in which it was typed, one after the other.
function typeIn(session, text) {
  if (!text || !session.id || session.ended || session.locked || isLocked()) return;
  session.typed.push(text);
  sendTyped(session);
}

async function sendTyped(session) {
  if (session.isSending) return;
  session.isSending = true;
  while (session.typed.length && !session.ended) {
    const letters = [...session.typed.join('')];
    const text = letters.slice(0, TYPED_MOST).join('');
    session.typed = letters.length > TYPED_MOST ? [letters.slice(TYPED_MOST).join('')] : [];
    try {
      await askTerminal(session, { write: { id: session.id, text } });
    } catch (failure) {
      // Whether it arrived is not known, so it is never sent twice.
      session.typed = [];
      if (failure.code === 'ssh.terminal_locked') session.locked = true;
      else session.away = failure;
      draw();
    }
  }
  session.isSending = false;
}

let resizing = null;
function resizeTerminal(session, columns, rows) {
  const [wide, high] = session.size;
  if (columns === wide && rows === high) return;
  session.size = [columns, rows];
  session.screen.resize(columns, rows);
  if (!session.id || session.ended) return;
  clearTimeout(resizing);
  resizing = setTimeout(() => askTerminal(session, { size: { id: session.id, columns, rows } }).catch(() => {}), 150);
}

async function renewTerminal(session) {
  try {
    await askTerminal(session, { renew: { id: session.id } });
    session.locked = false;
  } catch (failure) {
    if (failure.code === LOCKED) state.unlocked = false;
    addProblem('The terminal stays locked', failure);
  }
  wantFocus('terminal-input');
}

function closeTerminal(session) {
  terminals.delete(session.machine);
  if (session.poll) session.poll.abort();
  session.poll = null;
  if (session.id && !session.ended) askTerminal(session, { close: { id: session.id } }).catch(() => {});
}

function leaveTerminal(session) {
  closeTerminal(session);
  goBack();
}
