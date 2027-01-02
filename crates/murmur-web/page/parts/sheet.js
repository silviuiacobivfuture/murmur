// The sheet of the parts of a Claude Code: its MCP servers and its CLAUDE.md files. The
// machine of the agent reads and changes them.

const PARTS_PATIENCE = 80000;
const WAITS = 'murmur waits for the machine of the agent';
// As `ClaudeScreen` in murmur-proto.
const PARTS = {
  servers: { title: 'MCP servers', list: (sheet) => serverList(sheet) },
  memory: { title: 'CLAUDE.md', list: (sheet) => memoryList(sheet) },
};

// Why its machine cannot be asked now.
function offOf({ who }) {
  const found = agentAt(who);
  if (!found) return `${oneLine(who, 120)} is not enabled now`;
  return found.machine.online ? null : `${found.machine.name} cannot be reached`;
}

function openParts(seat, screen) {
  if (isLocked()) {
    openOverlay({ ...pinPrompt('unlock'), then: () => openParts(seat, screen) });
    return;
  }
  const sheet = { kind: 'parts', isSheet: true, seat, screen, view: partsView, found: null, failure: null, waiting: false, form: null, writing: null, asks: null, login: null, done: '', restart: false };
  openOverlay(sheet);
  readParts(sheet);
}

// Returns what the machine of the agent says. A failure stays in the sheet, with all that was typed.
async function askParts(sheet, body) {
  Object.assign(sheet, { failure: null, waiting: true });
  draw();
  let reply = null;
  try {
    reply = await call('asks/drive', body, PARTS_PATIENCE);
  } catch (failure) {
    if (failure.code === LOCKED) state.unlocked = false;
    if (state.overlay === sheet) Object.assign(sheet, { failure });
    else addProblem(`murmur does not know if the Claude Code of ${sheet.seat.name} is changed`, failure);
  }
  sheet.waiting = false;
  draw();
  return reply;
}

const agentOf = ({ seat }) => {
  const [agent, machine] = seat.who.split('@');
  return { agent, machine };
};

async function readParts(sheet) {
  const found = await askParts(sheet, { ask: 'parts', agent: agentOf(sheet) });
  if (found) Object.assign(sheet, { found });
  draw();
}

// First without a yes, so that the machine says what happens. What its Claude does at once needs no question.
async function changePart(sheet, change, { sure = false, password = null } = {}) {
  const reply = await askParts(sheet, { ask: 'change', agent: agentOf(sheet), change, ...(sure && { sure }), ...(password && { password }) });
  if (!reply) return;
  if (reply.drive === 'asks') Object.assign(sheet, { asks: { change, lines: reply.lines, isSecret: reply.password, password: '' } });
  else {
    const isOpen = state.overlay === sheet;
    const text = reply.drive === 'began' ? `${sheet.seat.name} does it when its turn is over. The chat shows what comes of it.` : reply.text;
    if (change.put_memory) memoryTexts.delete(memoryKey(sheet, change.put_memory.file));
    Object.assign(sheet, { asks: null, form: null, writing: null, done: text, restart: sheet.restart || Boolean(reply.restart) });
    if (isOpen) readParts(sheet);
    else addDone(text);
  }
  draw();
}

function partList(sheet) {
  const { found, seat } = sheet;
  if (!found) return sheet.waiting ? note('Asking its machine') : null;
  const at = agentAt(seat.who);
  const canRestart = at && (factsOf(at.machine)?.restartable || []).includes(at.agent.name);
  return [
    sheet.restart && h('div', { key: 'restart', class: 'line wraps' }, grow(note('The change counts from the next start of the agent.')),
      canRestart && button('Restart agent', () => withScript(machinesScript, (made) => openOverlay(made.restartAgent(at.machine, at.agent.name))), { icon: 'ARROWS_CLOCKWISE', small: true, blocked: blocked() })),
    found.unread.length > 0 && h('p', { key: 'unread', class: 'line top warn', role: 'status' }, icon('WARNING', 16, 'own'), h('span', null, `murmur cannot read ${found.unread.map((file) => oneLine(file, 200)).join(', ')}. What is in it is missing here.`)),
    PARTS[sheet.screen].list(sheet),
  ];
}

// What the machine says before the yes, and the password if something new can run after it.
function partQuestion(sheet) {
  const { asks, waiting } = sheet;
  const does = () => changePart(sheet, asks.change, { sure: true, password: asks.password });
  const why = blocked() || (waiting && 'murmur waits for the machine of the agent') || (asks.isSecret && !asks.password && 'Enter your murmur password first');
  return [
    h('div', { key: 'effects', class: 'lines effects' }, h('p', { class: 'medium' }, 'What happens:'), h('ul', null, asks.lines.map((text) => h('li', null, withCode(text))))),
    asks.isSecret && checkedField('server-password', 'Murmur password', asks.password, (value) => { asks.password = value; }, {
      type: 'password', autocomplete: 'off', help: 'This decides what runs on that machine, so the PIN is not enough.', onkeydown: (event) => event.key === 'Enter' && !why && does(),
    }),
    h('div', { key: 'answers', class: 'line ends' }, button('Back', () => { sheet.asks = null; draw(); }, { id: 'server-back' }),
      button(asks.change.remove_server ? 'Remove it' : 'Save it', does, { id: 'server-yes', look: asks.change.remove_server ? 'danger' : 'primary', blocked: why })),
  ];
}

function questionTitle({ put_server: server, put_memory: memory, remove_server: gone }) {
  if (gone) return `Remove ${oneLine(gone.name, 80)}?`;
  return `Save ${server ? oneLine(server.name, 80) : MEMORY_FILES[memory.file][0]}?`;
}

function partsView(sheet) {
  const { seat, asks, form, writing, failure, done, waiting } = sheet;
  const off = offOf(seat);
  const title = asks ? questionTitle(asks.change) : form ? (form.was ? `Change ${oneLine(form.was.name, 80)}` : 'Add a server') : writing ? MEMORY_FILES[writing.file][0] : `${PARTS[sheet.screen].title}: ${seat.name}`;
  return [
    overlayTitle(title),
    h('div', { key: 'all', class: 'scroll servers-sheet', 'aria-busy': String(waiting) },
      off && h('p', { key: 'off', class: 'line top warn', role: 'status' }, icon('WIFI_SLASH', 16, 'own'), h('span', null, `${off}.`)),
      failure && h('div', { key: 'failure', role: 'alert', class: 'lines' }, failureLines(failure), !asks && !form && line(button('Try again', () => (writing ? readMemory(sheet) : readParts(sheet)), { small: true }))),
      !asks && !form && !writing && done && h('p', { key: 'done', class: 'line top good', role: 'status' }, icon('CHECK_CIRCLE', 16, 'own'), h('span', null, done)),
      asks ? partQuestion(sheet) : form ? serverForm(sheet) : writing ? memoryForm(sheet) : [
        partList(sheet),
        sheet.found && line(button('Look again', () => readParts(sheet), { icon: 'ARROWS_CLOCKWISE', blocked: waiting && 'murmur waits for the machine of the agent' })),
      ]),
  ];
}
