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

function serverRow(sheet, one) {
  const [glyph, title, tone, help] = stateOfServer(one);
  const scope = scopeOfServer(one);
  const reason = sheet.waiting ? 'murmur waits for the machine of the agent' : blocked() || offOf(sheet.seat);
  const live = reason || (!sheet.found.is_live && 'The agent is closed, or its Claude Code is too old for this');
  const name = oneLine(one.name, 80);
  const small = (label, does, icon_, why, more) => button(label, does, { icon: icon_, small: true, blocked: why, 'aria-label': `${label}: ${name}`, ...more });
  const isOff = one.state === 'disabled';
  const turn = (on) => changePart(sheet, { turn_server: { name: one.name, on } }, { sure: true });
  return h('div', { key: `${scope} ${one.name}`, class: 'well server', role: 'group', 'aria-label': `${name}, ${title}` },
    h('div', { class: 'line wraps' }, grow(word(name, 'medium')), badge(glyph, title, tone)),
    one.shown && h('p', { class: 'small' }, h('code', null, oneLine(serverLine(one.shown), 400))),
    h('p', { class: 'small soft' }, [SCOPES[scope][0], one.tools && one.tools.length && `${one.tools.length} ${one.tools.length === 1 ? 'tool' : 'tools'}`, one.shown && one.shown.env && one.shown.env.length && `Variables: ${one.shown.env.join(', ')}`, one.shown && one.shown.headers && one.shown.headers.length && `Headers: ${one.shown.headers.join(', ')}`].filter(Boolean).join(' · ')),
    help && h('p', { class: 'small soft' }, help),
    one.tools && one.tools.length > 0 && h('details', null, h('summary', { class: 'small' }, `Tools of ${name}`), h('p', { class: 'small soft wrapped' }, one.tools.map((tool) => oneLine(tool, 80)).join(', '))),
    h('div', { class: 'line wraps' },
      one.state !== 'unapproved' && one.name !== 'plugin:murmur:murmur' && small(isOff ? 'Turn on' : 'Turn off', () => turn(isOff), isOff ? 'CHECK' : 'PROHIBIT', live),
      !isOff && one.state !== 'unapproved' && small('Connect again', () => changePart(sheet, { reconnect_server: { name: one.name } }, { sure: true }), 'ARROWS_CLOCKWISE', live, { tip: 'This tests it too' }),
      one.state === 'needs-auth' && small('Log in', () => { sheet.login = sheet.login === one.name ? null : one.name; draw(); }, 'KEY', null),
      !isFixed(one) && small('Change', () => openServerForm(sheet, one), 'PENCIL_SIMPLE', reason),
      scope !== 'other' && small('Remove', () => changePart(sheet, { remove_server: { name: one.name, scope } }), 'X', reason)),
    sheet.login === one.name && h('div', { class: 'lines' }, note(LOGIN_NOTE), h('p', null, h('code', null, loginCommand(sheet.found.folder, one.name))),
      line(button('Copy the command', () => copyText(loginCommand(sheet.found.folder, one.name), 'Copied the command'), { icon: 'COPY', small: true }))));
}

function serverList(sheet) {
  const { found, waiting, seat } = sheet;
  return [
    !found.is_live && h('p', { key: 'closed', class: 'line top small soft' }, icon('CLOCK', 14), h('span', null, 'The agent does not say how they stand. This is what its files say.')),
    found.servers.length ? h('div', { key: 'list', class: 'lines server-list' }, found.servers.map((one) => serverRow(sheet, one))) : empty('WRENCH', 'This agent has no MCP servers', SERVERS_NOTE),
    line(button('Add a server', () => openServerForm(sheet, null), { id: 'server-add', icon: 'PLUS', look: 'primary', blocked: blocked() || offOf(seat) || (waiting && WAITS) })),
  ];
}
