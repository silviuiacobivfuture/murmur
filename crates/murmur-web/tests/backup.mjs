// Backups and a lost machine, as the page shows and asks for them. The server is imitated:
// it notes what is asked.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join(' '); }
  get all() { return [this, ...this.kids.flatMap((kid) => kid.all)]; }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const login = { has_password: true, machines: [{ name: 'desk', is_this: true, online: true }, { name: 'laptop', is_this: false, online: true }] };
const status = {
  version: '0.7.0', room: 'home', pin_set: true, lead: null, transfers: [], phones: [], questions: [], approvals: [], changes: [], removed_talks: [], humans: [], invitations: [], popups: 'simple', login,
  machines: [{ id: [1], name: 'desk', online: true, is_this: true, facts: null, round_trip_micros: null, queued: 0, agents: [] }],
  rooms: [{ id: 'a'.repeat(32), name: 'home', is_own: true, is_shown: true, has_page: true, machines: 1, online: 1, waiting: 0, agents: [], pin_set: true }],
  settings: { purpose: { text: '' }, done: { text: '' }, rules: { text: '' }, language: 'en', approval: 'ask', tasks: false, projects: [], finisher: 'you', agents: [], lacks: [] },
};
const RIGHT = 'correct horse battery';
const asked = [];
const SECRET = 'a horse of its own';
const AT = 1800000000000;
const has = { at: AT, machine: 'desk', version: '0.9.0', system: 'Linux', rooms: [{ id: [1], name: 'home', is_own: true, entries: 40, newest: AT, agents: [{ name: 'api', folder: '/home/ann/api' }] }], machines: ['desk', 'laptop'], plane: 1 };
let there = { machines: ['laptop'], address: '100.64.0.7:47800' };
const backup = {
  show: () => ({ backup: 'state', auto: { on: false, copies: false, files: false }, has_secret: false, folder: '/home/ann/backups', copied: [], not_copied: [], files: [{ file: '/media/disk/desk.murmur-backup', bytes: 2000000, at: AT, of: 'laptop' }] }),
  make: ({ file }) => ({ backup: 'made', file: file || '/home/ann/backups/a', bytes: 2000000, has }),
  auto: ({ settings }) => ({ ...backup.show(), auto: settings, has_secret: true }),
  look: () => ({ backup: 'preview', has, bytes: 2000000, rooms: ['back'], replaces: ['Text for all agents'], no_folder: has.rooms[0].agents, there, has_password: true }),
  restore: () => ({ backup: 'restored', rooms: ['home'], waiting: [], invite: ['shop'], no_folder: [], before: '/home/ann/before.murmur-backup' }),
  look_lost: ({ machine }) => ({ backup: 'lost', machine, online: true, rooms: ['home', 'shop'], only_there: ['garden'], leads: [], serves_page: false, plane: true, backups: [] }),
  lost: () => ({ backup: 'removed', missed: ['client'] }),
};
const fetch = async (path, { body }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '').split('?')[0];
  const sent = body && JSON.parse(body);
  let [code, reply] = [200, null];
  if (name === 'status') reply = { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status };
  if (name === 'history') reply = [];
  if (name === 'inbox') reply = { items: [], more: false };
  if (name === 'asks/backup') {
    if (sent.ask !== 'show') asked.push(sent);
    const isWrong = sent.secret && sent.secret !== SECRET;
    [code, reply] = isWrong ? [409, { code: 'backup.password', message: 'this is not the password of the backup', why: 'w', fix: 'f' }] : [200, backup[sent.ask](sent)];
  }
  return { status: code, ok: code < 300, headers: { get: () => null }, text: async () => (reply ? JSON.stringify(reply) : '') };
};
const context = vm.createContext({
  Node, URL, console, fetch, AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout,
  document: {
    hidden: false, createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: () => new Node(), addEventListener() {},
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(), querySelector: () => ({}), activeElement: { nodeName: 'BODY' },
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', href: 'https://desk.example/', pathname: '/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280, innerHeight: 800,
});
context.window = context;
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n');
const run = (code) => vm.runInContext(code, context);
run(listed('src/assets.rs'));
context.document.getElementById = (name) => (['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
run(listed('src/inbox.rs'));
for (const file of ['more', 'own', 'backup']) run(`(() => { ${listed(`src/${file}.rs`)} })()`);
const settled = () => new Promise((ok) => { setTimeout(ok, 30); });
const show = (more = {}) => {
  context.given = { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status: { ...status, login: { ...login, ...more } } };
  status.login = context.given.status.login;
  run('applyStatus(given); state.phase = "ready"; state.connection = "online"; state.overlay = null; notices.done = null');
};
const settings = () => run("h('div', null, backupScript.made.settings())");
const sheet = () => run("h('div', null, state.overlay && overlayView(state.overlay))");
const button = (tree, name) => tree.all.find((node) => node.attributes.type === 'button' && (node.attributes['aria-label'] || node.text.trim()) === name) || assert.fail(`no button "${name}" in ${tree.text}`);
const press = async (tree, name) => { button(tree, name).onclick(); await settled(); };
const write = (values) => { context.values = values; run('Object.assign(state.overlay, values)'); };
const shows = (tree, ...texts) => { for (const text of texts) assert.ok(tree.text.includes(text), `${text} in ${tree.text}`); };
const plain = (value) => JSON.parse(JSON.stringify(value));
const last = () => plain(asked.at(-1));
show();
await settled();

settings();
await settled();
await settled();

// A new one: it has a password of its own, typed twice.
shows(settings(), 'Automatic backups', 'Off', 'Backups on this machine', ', of laptop');
await press(settings(), 'Make a backup');
write({ secret: 'short', repeated: 'short', password: RIGHT });
assert.equal(button(sheet(), 'Make the backup').attributes['aria-disabled'], 'true');
write({ secret: SECRET, repeated: 'another' });
assert.equal(button(sheet(), 'Make the backup').attributes['data-tip'], 'The two passwords differ');
write({ repeated: SECRET, file: 'desk' });
assert.match(button(sheet(), 'Make the backup').attributes['data-tip'], /whole path/);
write({ file: '', files: true });
await press(sheet(), 'Make the backup');
assert.deepEqual(last(), { ask: 'make', file: null, secret: SECRET, files: true, password: RIGHT });
shows(sheet(), 'The backup is ready', 'It has 1 room, 40 log entries, 1 Plane account and no files.');
assert.equal(run('state.overlay.secret + state.overlay.password'), '');
run('closeOverlay()');

// The automatic ones.
await press(settings(), 'Turn on automatic backups');
write({ secret: SECRET, repeated: SECRET, password: RIGHT, copies: true });
await press(sheet(), 'Save');
assert.deepEqual(last(), { ask: 'auto', settings: { on: true, copies: true, files: false }, secret: SECRET, password: RIGHT });
assert.equal(run('state.overlay'), null);

// Bring one back: a wrong password, what is in it, and each machine that answers by name.
await press(settings(), 'Choose a backup to bring back');
write({ file: '/media/disk/desk.murmur-backup', secret: 'a wrong one' });
await press(sheet(), 'Show what is in it');
shows(sheet(), 'this is not the password of the backup');
write({ secret: SECRET });
await press(sheet(), 'Show what is in it');
shows(sheet(), 'What is in the backup', 'What it replaces on this machine', 'api: /home/ann/api', 'What it cannot bring back', 'Some of your machines answer: laptop');
write({ password: RIGHT });
assert.match(button(sheet(), 'Bring it back').attributes['data-tip'], /Choose what the other machines are/);
write({ areLost: true });
assert.match(button(sheet(), 'Bring it back').attributes['data-tip'], /laptop is lost/);
run("state.overlay.named.add('laptop')");
await press(sheet(), 'Bring it back');
assert.deepEqual(last().how, { alone: { lost: ['laptop'] } });
shows(sheet(), 'The backup is back', 'The state from before is in /home/ann/before.murmur-backup', 'shop');
run('closeOverlay()');

// Through a machine that murmur did not find, by its address.
await press(settings(), 'Choose a backup to bring back');
write({ file: '/media/disk/desk.murmur-backup', secret: SECRET });
await press(sheet(), 'Show what is in it');
write({ address: 'laptop', password: RIGHT, others: 'the one of there' });
assert.match(button(sheet(), 'Bring it back').attributes['data-tip'], /no address/);
write({ address: '100.64.0.9' });
await press(sheet(), 'Bring it back');
assert.deepEqual(last().how, { through: { through: '100.64.0.9:47800', password: 'the one of there' } });
run('closeOverlay()');

// Through the other machine, with its password.
await press(settings(), 'Choose a backup to bring back');
write({ file: '/media/disk/desk.murmur-backup', secret: SECRET });
await press(sheet(), 'Show what is in it');
write({ areLost: false, password: RIGHT });
assert.match(button(sheet(), 'Bring it back').attributes['data-tip'], /password of the other machines/);
write({ others: 'the one of there' });
await press(sheet(), 'Bring it back');
assert.deepEqual(last().how, { through: { through: '100.64.0.7:47800', password: 'the one of there' } });
run('closeOverlay()');

// Nobody answers, so nothing is asked about other machines.
there = null;
await press(settings(), 'Choose a backup to bring back');
write({ file: '/media/disk/desk.murmur-backup', secret: SECRET });
await press(sheet(), 'Show what is in it');
assert.ok(!sheet().text.includes('Some of your machines answer'));
write({ password: RIGHT });
await press(sheet(), 'Bring it back');
assert.deepEqual(last().how, { alone: { lost: [] } });
run('closeOverlay()');

// A lost machine: first what only it has, then the password, then the next one.
run("backupScript.made.lost('laptop')");
await settled();
shows(sheet(), 'Is laptop lost?', 'laptop is on now', 'These rooms: garden', 'The key of a Plane account', 'What somebody who has it can still read');
write({ password: RIGHT });
await press(sheet(), 'It is lost');
assert.deepEqual(last(), { ask: 'lost', machine: 'laptop', password: RIGHT });
shows(sheet(), 'laptop left all your machines and rooms', 'In the room client', 'Change the password');
