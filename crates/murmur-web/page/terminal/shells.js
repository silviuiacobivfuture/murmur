// Terminals that are open: what each shows, and what is typed. The machine keeps one for
// a minute after nobody asks for it, so it goes on while the Human looks at something else.

const READ_WAIT = 20000;
const TYPED_MOST = 8000;
const terminals = new Map();

const hasTerminal = (id) => terminals.has(id) && !terminals.get(id).ended;

let shells = 0;
const newTerminal = (id) => {
  shells += 1;
  const shell = { number: shells, room: here.id, name: '', machine: id, id: null, user: '', screen: null, after: 0, typed: [], isSending: false, poll: null, size: [80, 24], locked: false, ended: false, failure: null, away: null, opening: false };
  shell.screen = new Screen(80, 24, (text) => typeIn(shell, text));
  return shell;
};

const askTerminal = (shell, act, patience = 45000, stop = null) => {
  // It stays with its room, whichever is shown. The machine can get another name.
  const machine = shell.room === here.id && machineById(shell.machine);
  if (machine) shell.name = machine.name;
  return call('asks/ssh', { ask: 'terminal', machine: shell.name, act }, patience, shell.room, stop);
};

function openTerminal(machine) {
  const id = hex(machine.id);
  state.machine = id;
  if (!hasTerminal(id)) terminals.set(id, newTerminal(id));
  openView('Terminal');
  wantFocus('terminal-input');
}

// Once its place is known, so that the shell begins with the right size.
async function beginTerminal(shell) {
  shell.opening = true;
  const [columns, rows] = shell.size;
  try {
    const { opened } = await askTerminal(shell, { open: { columns, rows } });
    if (terminals.get(shell.machine) !== shell) {
      askTerminal({ ...shell }, { close: { id: opened.id } }).catch(() => {});
      return;
    }
    Object.assign(shell, { id: opened.id, user: opened.user, failure: null });
    followTerminal(shell);
  } catch (failure) {
    shell.failure = failure;
    if (failure.code === LOCKED) state.unlocked = false;
  }
  shell.opening = false;
  draw();
}

async function followTerminal(shell) {
  const poll = new AbortController();
  shell.poll = poll;
  let wrong = 0;
  while (shell.poll === poll && !shell.ended) {
    try {
      const { said } = await askTerminal(shell, { read: { id: shell.id, after: shell.after, wait_ms: shell.away ? 0 : READ_WAIT } }, 45000, poll);
      if (shell.poll !== poll) return;
      const isNews = shell.away || shell.locked !== said.locked || said.ended;
      Object.assign(shell, { after: said.next, locked: said.locked, ended: said.ended, away: null });
      wrong = 0;
      if (said.text) shell.screen.write(said.text);
      showScreen(shell);
      if (isNews) draw();
      if (said.ended) say('The terminal is closed');
      // Programs that write much are read in larger pieces.
      await pause(said.text ? 25 : 200);
    } catch (failure) {
      if (shell.poll !== poll) return;
      const isOver = failure.code === 'ssh.terminal_gone' || failure.code === 'ssh.not_allowed' || failure.code === 'room.unknown';
      if (isOver) Object.assign(shell, { ended: true, failure });
      else shell.away = failure;
      draw();
      wrong += 1;
      await pause(Math.min(1000 * wrong, 5000));
    }
  }
}

// Sent in the order in which it was typed, one after the other.
function typeIn(shell, text) {
  if (!text || !shell.id || shell.ended || shell.locked || isLocked()) return;
  shell.typed.push(text);
  sendTyped(shell);
}

async function sendTyped(shell) {
  if (shell.isSending) return;
  shell.isSending = true;
  while (shell.typed.length && !shell.ended) {
    const letters = [...shell.typed.join('')];
    const text = letters.slice(0, TYPED_MOST).join('');
    shell.typed = letters.length > TYPED_MOST ? [letters.slice(TYPED_MOST).join('')] : [];
    try {
      await askTerminal(shell, { write: { id: shell.id, text } });
    } catch (failure) {
      // Whether it arrived is not known, so it is never sent twice.
      shell.typed = [];
      if (failure.code === 'ssh.terminal_locked') shell.locked = true;
      else shell.away = failure;
      draw();
    }
  }
  shell.isSending = false;
}

let resizing = null;
function resizeTerminal(shell, columns, rows) {
  const [wide, high] = shell.size;
  if (columns === wide && rows === high) return;
  shell.size = [columns, rows];
  shell.screen.resize(columns, rows);
  if (!shell.id || shell.ended) return;
  clearTimeout(resizing);
  resizing = setTimeout(() => askTerminal(shell, { size: { id: shell.id, columns, rows } }).catch(() => {}), 150);
}

async function renewTerminal(shell) {
  try {
    await askTerminal(shell, { renew: { id: shell.id } });
    shell.locked = false;
  } catch (failure) {
    if (failure.code === LOCKED) state.unlocked = false;
    addProblem('The terminal stays locked', failure);
  }
  wantFocus('terminal-input');
}

function closeTerminal(shell) {
  terminals.delete(shell.machine);
  if (shell.poll) shell.poll.abort();
  shell.poll = null;
  if (shell.id && !shell.ended) askTerminal(shell, { close: { id: shell.id } }).catch(() => {});
}

function leaveTerminal(shell) {
  closeTerminal(shell);
  goBack();
}
