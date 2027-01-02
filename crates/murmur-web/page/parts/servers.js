// The MCP servers of an agent: what /mcp and `claude mcp` are in Claude Code. The machine of
// the agent reads and changes them. No key comes back from it, so none is ever shown here.

const SERVERS_NOTE = 'An MCP server gives an agent more tools. It is a program that runs on that machine, or a service that gets what the agent sends to it.';
const LOGIN_NOTE = 'It wants a login in a browser. Run this in a terminal on that machine, then connect it again:';
// As `ClaudeScope` and `McpState` in murmur-proto.
const SCOPES = {
  folder: ['This folder', 'For you, in the folder of this agent.'],
  project: ['This project', 'For everybody who has the project. It is in a file of the project, so a key cannot be in it.'],
  all: ['All folders', 'For you, in all folders of that machine.'],
  other: ['Not from you', 'A plugin, your account or your organization brought it.'],
};
const SERVER_STATES = {
  connected: ['CHECK_CIRCLE', 'Connected', 'good', ''],
  pending: ['HOURGLASS', 'It connects', 'plain', ''],
  failed: ['WARNING_CIRCLE', 'Not connected', 'bad', 'It did not start, or it did not answer. Look at its command, its address and its key. Then connect it again.'],
  'needs-auth': ['KEY', 'It needs a login', 'warn', 'Change its key, or log in with a browser on that machine.'],
  disabled: ['CIRCLE_DASHED', 'Off', 'plain', 'Turn it on to use it.'],
  unapproved: ['HAND_PALM', 'It waits for a yes', 'warn', 'It came with the project. Claude Code asks about it in the terminal of the agent, at the next start.'],
  unknown: ['CIRCLE_DASHED', 'Not known', 'plain', 'It counts from the next start of the agent.'],
};
const PARTS_PATIENCE = 80000;

const stateOfServer = ({ state: how }) => SERVER_STATES[how] || SERVER_STATES.unknown;
const scopeOfServer = ({ scope }) => (SCOPES[scope] ? scope : 'other');
// What runs, or where it goes, in one line.
const serverLine = ({ command = '', args = [], url = '' }) => url || [command, ...args].map((text) => (!text || /\s/.test(text) ? `"${text}"` : text)).join(' ');
// A plugin, an account or a later Claude Code brought it, so murmur has no form for it.
const isFixed = (one) => scopeOfServer(one) === 'other' || !one.shown || Boolean(one.shown.fixed);

// Both can come from a file of somebody else, so a terminal must read them as plain words.
function loginCommand(folder, name) {
  const plain = (text) => (/^[a-zA-Z0-9_./:@-]+$/.test(text) ? text : `'${text.replaceAll("'", "'\\''")}'`);
  const isLine = (text) => !/\p{Cc}/u.test(text) && !text.startsWith('-');
  return isLine(folder) && isLine(name) ? `cd ${plain(folder)} && claude mcp login ${plain(name)}` : 'claude mcp';
}

// Why its machine cannot be asked now.
function offOf({ who }) {
  const found = agentAt(who);
  if (!found) return `${oneLine(who, 120)} is not enabled now`;
  return found.machine.online ? null : `${found.machine.name} cannot be reached`;
}

function openServers(seat) {
  if (isLocked()) {
    openOverlay({ ...pinPrompt('unlock'), then: () => openServers(seat) });
    return;
  }
  const sheet = { kind: 'servers', isSheet: true, seat, view: serversView, found: null, failure: null, waiting: false, form: null, asks: null, login: null, done: '', restart: false };
  openOverlay(sheet);
  readServers(sheet);
}

// Returns what the machine of the agent says. A failure stays in the sheet, with all that was typed.
async function askServers(sheet, body) {
  Object.assign(sheet, { failure: null, waiting: true });
  draw();
  let reply = null;
  try {
    reply = await call('asks/drive', body, PARTS_PATIENCE);
  } catch (failure) {
    if (failure.code === LOCKED) state.unlocked = false;
    if (state.overlay === sheet) Object.assign(sheet, { failure });
    else addProblem(`The MCP servers of ${sheet.seat.name} are not known to be changed`, failure);
  }
  sheet.waiting = false;
  draw();
  return reply;
}

const agentOf = ({ seat }) => {
  const [agent, machine] = seat.who.split('@');
  return { agent, machine };
};

async function readServers(sheet) {
  const found = await askServers(sheet, { ask: 'parts', agent: agentOf(sheet) });
  if (found) Object.assign(sheet, { found });
  draw();
}

// First without a yes, so that the machine says what happens. What its Claude does at once needs no question.
async function changeServer(sheet, change, { sure = false, password = null } = {}) {
  const reply = await askServers(sheet, { ask: 'change', agent: agentOf(sheet), change, ...(sure && { sure }), ...(password && { password }) });
  if (!reply) return;
  if (reply.drive === 'asks') Object.assign(sheet, { asks: { change, lines: reply.lines, isSecret: reply.password, password: '' } });
  else {
    const isOpen = state.overlay === sheet;
    const text = reply.drive === 'began' ? `${sheet.seat.name} does it when its turn is over. The chat shows what comes of it.` : reply.text;
    Object.assign(sheet, { asks: null, form: null, done: text, restart: sheet.restart || Boolean(reply.restart) });
    if (isOpen) readServers(sheet);
    else addDone(text);
  }
  draw();
}

function serverRow(sheet, one) {
  const [glyph, title, tone, help] = stateOfServer(one);
  const scope = scopeOfServer(one);
  const reason = sheet.waiting ? 'murmur waits for the machine of the agent' : blocked() || offOf(sheet.seat);
  const live = reason || (!sheet.found.is_live && 'The agent is closed, or its Claude Code is too old for this');
  const name = oneLine(one.name, 80);
  const small = (label, does, icon_, why, more) => button(label, does, { icon: icon_, small: true, blocked: why, 'aria-label': `${label}: ${name}`, ...more });
  const isOff = one.state === 'disabled';
  const turn = (on) => changeServer(sheet, { turn_server: { name: one.name, on } }, { sure: true });
  return h('div', { key: `${scope} ${one.name}`, class: 'well server', role: 'group', 'aria-label': `${name}, ${title}` },
    h('div', { class: 'line wraps' }, grow(word(name, 'medium')), badge(glyph, title, tone)),
    one.shown && h('p', { class: 'small' }, h('code', null, oneLine(serverLine(one.shown), 400))),
    h('p', { class: 'small soft' }, [SCOPES[scope][0], one.tools && one.tools.length && `${one.tools.length} ${one.tools.length === 1 ? 'tool' : 'tools'}`, one.shown && one.shown.env && one.shown.env.length && `Variables: ${one.shown.env.join(', ')}`, one.shown && one.shown.headers && one.shown.headers.length && `Headers: ${one.shown.headers.join(', ')}`].filter(Boolean).join(' · ')),
    help && h('p', { class: 'small soft' }, help),
    one.tools && one.tools.length > 0 && h('details', null, h('summary', { class: 'small' }, `Tools of ${name}`), h('p', { class: 'small soft wrapped' }, one.tools.map((tool) => oneLine(tool, 80)).join(', '))),
    h('div', { class: 'line wraps' },
      one.state !== 'unapproved' && one.name !== 'plugin:murmur:murmur' && small(isOff ? 'Turn on' : 'Turn off', () => turn(isOff), isOff ? 'CHECK' : 'PROHIBIT', live),
      !isOff && one.state !== 'unapproved' && small('Connect again', () => changeServer(sheet, { reconnect_server: { name: one.name } }, { sure: true }), 'ARROWS_CLOCKWISE', live, { tip: 'This tests it too' }),
      one.state === 'needs-auth' && small('Log in', () => { sheet.login = sheet.login === one.name ? null : one.name; draw(); }, 'KEY', null),
      !isFixed(one) && small('Change', () => openServerForm(sheet, one), 'PENCIL_SIMPLE', reason),
      scope !== 'other' && small('Remove', () => changeServer(sheet, { remove_server: { name: one.name, scope } }), 'X', reason)),
    sheet.login === one.name && h('div', { class: 'lines' }, note(LOGIN_NOTE), h('p', null, h('code', null, loginCommand(sheet.found.folder, one.name))),
      line(button('Copy the command', () => copyText(loginCommand(sheet.found.folder, one.name), 'Copied the command'), { icon: 'COPY', small: true }))));
}

function serverList(sheet) {
  const { found, seat } = sheet;
  if (!found) return sheet.waiting ? note('Asking its machine') : null;
  const at = agentAt(seat.who);
  const canRestart = at && (factsOf(at.machine)?.restartable || []).includes(at.agent.name);
  return [
    sheet.restart && h('div', { key: 'restart', class: 'line wraps' }, grow(note('The change counts from the next start of the agent.')),
      canRestart && button('Restart agent', () => withScript(machinesScript, (made) => openOverlay(made.restartAgent(at.machine, at.agent.name))), { icon: 'ARROWS_CLOCKWISE', small: true, blocked: blocked() })),
    found.unread.length > 0 && h('p', { key: 'unread', class: 'line top warn', role: 'status' }, icon('WARNING', 16, 'own'), h('span', null, `murmur cannot read ${found.unread.map((file) => oneLine(file, 200)).join(', ')}. What is in it is missing here.`)),
    !found.is_live && h('p', { key: 'closed', class: 'line top small soft' }, icon('CLOCK', 14), h('span', null, 'The agent does not say how they stand. This is what its files say.')),
    found.servers.length ? h('div', { key: 'list', class: 'lines server-list' }, found.servers.map((one) => serverRow(sheet, one))) : empty('WRENCH', 'This agent has no MCP servers', SERVERS_NOTE),
  ];
}

// What the machine says before the yes, and the password if something new can run after it.
function serverQuestion(sheet) {
  const { asks, waiting } = sheet;
  const does = () => changeServer(sheet, asks.change, { sure: true, password: asks.password });
  const why = blocked() || (waiting && 'murmur waits for the machine of the agent') || (asks.isSecret && !asks.password && 'Enter your murmur password first');
  return [
    h('div', { key: 'effects', class: 'lines effects' }, h('p', { class: 'medium' }, 'What happens:'), h('ul', null, asks.lines.map((text) => h('li', null, withCode(text))))),
    asks.isSecret && checkedField('server-password', 'Murmur password', asks.password, (value) => { asks.password = value; }, {
      type: 'password', autocomplete: 'off', help: 'Something new can run on that machine, so the PIN is not enough.', onkeydown: (event) => event.key === 'Enter' && !why && does(),
    }),
    h('div', { key: 'answers', class: 'line ends' }, button('Back', () => { sheet.asks = null; draw(); }, { id: 'server-back' }),
      button(asks.change.remove_server ? 'Remove it' : 'Save it', does, { id: 'server-yes', look: asks.change.remove_server ? 'danger' : 'primary', blocked: why })),
  ];
}

function serversView(sheet) {
  const { seat, asks, form, failure, done, waiting } = sheet;
  const off = offOf(seat);
  const title = asks ? `${asks.change.remove_server ? 'Remove' : 'Save'} ${oneLine((asks.change.remove_server || asks.change.put_server).name, 80)}?` : form ? (form.was ? `Change ${oneLine(form.was.name, 80)}` : 'Add a server') : `MCP servers: ${seat.name}`;
  return [
    overlayTitle(title),
    h('div', { key: 'all', class: 'scroll servers-sheet', 'aria-busy': String(waiting) },
      off && h('p', { key: 'off', class: 'line top warn', role: 'status' }, icon('WIFI_SLASH', 16, 'own'), h('span', null, `${off}.`)),
      failure && h('div', { key: 'failure', role: 'alert', class: 'lines' }, failureLines(failure), !asks && !form && line(button('Try again', () => readServers(sheet), { small: true }))),
      !asks && !form && done && h('p', { key: 'done', class: 'line top good', role: 'status' }, icon('CHECK_CIRCLE', 16, 'own'), h('span', null, done)),
      asks ? serverQuestion(sheet) : form ? serverForm(sheet) : [
        serverList(sheet),
        sheet.found && line(button('Add a server', () => openServerForm(sheet, null), { id: 'server-add', icon: 'PLUS', look: 'primary', blocked: blocked() || off }),
          button('Look again', () => readServers(sheet), { icon: 'ARROWS_CLOCKWISE', blocked: waiting && 'murmur waits for the machine of the agent' })),
      ]),
  ];
}
