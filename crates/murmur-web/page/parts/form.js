// The form of one MCP server. What a guide shows can be pasted, and only fills it in. A value
// that is there already never comes to the page: it stays, until somebody types a new one.

const KINDS = [['stdio', 'A program on that machine'], ['http', 'A service with an address'], ['sse', 'A service with an address, the old way (SSE)']];
const emptyValue = () => ({ name: '', value: '', isKept: false });

function openServerForm(sheet, one) {
  const shown = (one && one.shown) || {};
  const held = (names) => (names || []).map((name) => ({ name, value: '', isKept: true }));
  sheet.form = {
    was: one, paste: '', name: one ? one.name : '', scope: one ? one.scope : 'folder', kind: shown.kind || 'stdio',
    command: shown.command || '', args: (shown.args || []).join('\n'), url: shown.url || '', env: held(shown.env), headers: held(shown.headers),
  };
  Object.assign(sheet, { failure: null, done: '' });
  wantFocus(one ? 'server-command-field' : 'server-paste');
}

// `~!name` is the name of a secret, as `McpValue::typed` in murmur-proto reads it.
function valueOf({ value, isKept }) {
  const text = value.trim();
  if (isKept && !text) return 'kept';
  const [, name] = /^~!(\p{L}[\p{L}\p{N}_.-]*)$/u.exec(text) || [];
  return name ? { named: name } : { typed: text };
}

function draftOf({ kind, command, args, url, env, headers }) {
  const all = (values) => Object.fromEntries(values.filter(({ name }) => name.trim()).map((one) => [one.name.trim(), valueOf(one)]));
  return kind === 'stdio'
    ? { kind, command: command.trim(), args: args.split('\n').filter((text) => text.trim()), env: all(env) }
    : { kind, url: url.trim(), headers: all(headers) };
}

// The machine reads it, so that the page and the other screens understand the same.
async function readPasted(sheet) {
  const { form } = sheet;
  const reply = await askServers(sheet, { ask: 'read_server', text: form.paste });
  if (!reply) return;
  const { name, scope, server } = reply;
  const filled = (values) => Object.entries(values || {}).map(([key, value]) => ({ name: key, value: value.typed ?? (value.named ? `~!${value.named}` : ''), isKept: false }));
  Object.assign(form, {
    paste: '', name: name || form.name, scope: scope || form.scope, kind: server.kind, command: server.command || '', args: (server.args || []).join('\n'), url: server.url || '', env: filled(server.env), headers: filled(server.headers),
  });
  wantFocus('server-name-field');
}

const areaField = (id, label, value, change, hint, help) => h('label', { key: id, class: 'checked' }, h('span', { class: 'small medium' }, label),
  h('span', { class: 'well field long-field' }, h('textarea', { id, rows: 3, value, placeholder: hint, autocapitalize: 'none', spellcheck: 'false', oninput: (event) => { change(event.target.value); draw(); } })), help && h('span', { class: 'small soft' }, help));

function valueRows(form, key, title, about) {
  const all = form[key];
  return h('div', { key, class: 'lines server-values', role: 'group', 'aria-label': title }, word(title, 'small medium'),
    all.map((one, at) => h('div', { key: `${key} ${at}`, class: 'line wraps server-value' },
      field(`${key}-name-${at}`, 'Name', one.name, (value) => { one.name = value; }, { readonly: one.isKept ? '' : null }),
      field(`${key}-value-${at}`, one.isKept ? 'It stays. Type a new one to change it' : 'Value', one.value, (value) => { one.value = value; }, { type: 'password', 'aria-label': `Value of ${one.name || title}` }),
      iconButton('X', `Take out ${one.name || 'this line'}`, () => { all.splice(at, 1); draw(); }))),
    line(button('Add one', () => { all.push(emptyValue()); wantFocus(`${key}-name-${all.length - 1}`); }, { icon: 'PLUS', small: true, id: `${key}-add` })), h('span', { class: 'small soft' }, about));
}

function serverForm(sheet) {
  const { form, waiting } = sheet;
  const isProgram = form.kind === 'stdio';
  const missing = !form.name.trim() ? 'Give it a name first' : isProgram ? !form.command.trim() && 'Type its command first' : !form.url.trim() && 'Type its address first';
  const save = () => changeServer(sheet, { put_server: { name: form.name.trim(), scope: form.scope, server: draftOf(form), ...(form.was && { replaces: true }) } });
  const text = (key, label, hint, help) => checkedField(`server-${key}-field`, label, form[key], (value) => { form[key] = value; }, { hint, help });
  const busy = waiting && 'murmur waits for the machine of the agent';
  return [
    !form.was && h('div', { key: 'paste', class: 'lines' },
      areaField('server-paste', 'Paste what the guide of the server shows', form.paste, (value) => { form.paste = value; }, 'claude mcp add …', 'A line with claude mcp add, or JSON. It only fills in the form below.'),
      line(button('Fill in the form', () => readPasted(sheet), { id: 'server-read', small: true, blocked: busy || (!form.paste.trim() && 'Paste something first') }))),
    !form.was && text('name', 'Name', 'shop-db'),
    !form.was && h('div', { key: 'scope', class: 'lines', role: 'radiogroup', 'aria-label': 'For whom it counts' }, word('For whom it counts', 'small medium'),
      ['folder', 'project', 'all'].map((scope) => choiceRow({ key: scope, isOn: form.scope === scope, glyph: 'CIRCLE_DASHED', title: SCOPES[scope][0], about: SCOPES[scope][1] }, () => { form.scope = scope; draw(); }))),
    h('div', { key: 'kind', class: 'lines', role: 'radiogroup', 'aria-label': 'What it is' }, word('What it is', 'small medium'),
      KINDS.map(([kind, title]) => choiceRow({ key: kind, isOn: form.kind === kind, glyph: 'CIRCLE_DASHED', title, about: '' }, () => { form.kind = kind; draw(); }))),
    isProgram && text('command', 'Command', 'npx'),
    isProgram && areaField('server-args', 'Arguments, one on each line', form.args, (value) => { form.args = value; }, '-y\nshop-mcp', form.was && form.args.includes('•••') && 'A key stands as •••. Leave it, and it stays.'),
    !isProgram && text('url', 'Address', 'https://shop.example/mcp'),
    isProgram ? valueRows(form, 'env', 'Variables', 'Such as API_KEY. Nobody sees a value here again.') : valueRows(form, 'headers', 'Headers', 'Such as Authorization. Nobody sees a value here again.'),
    h('div', { key: 'answers', class: 'line ends' }, button('Back', () => { Object.assign(sheet, { form: null, failure: null }); draw(); }, { id: 'server-cancel' }),
      button('Go on', save, { id: 'server-save', look: 'primary', blocked: blocked() || busy || missing })),
  ];
}
