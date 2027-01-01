// The murmur password and the machines of the Human, as the settings of the page show and
// ask for them. The server is imitated: it notes what is asked.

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
const room = (id, name, state) => ({ id: new Array(16).fill(id), name, is_own: true, machines: ['laptop'], state });
const RIGHT = 'correct horse battery';
const asked = [];
const own = {
  find: () => ({ login: 'found', humans: [{ group: [3], name: null, machines: ['laptop'], address: '100.64.0.7:47800' }], silent: [] }),
  rooms: () => ({ login: 'rooms', rooms: [room(1, 'home', 'here'), room(2, 'shop', 'open'), room(3, 'garden', 'away')] }),
  enter: () => ({ login: 'rooms', rooms: [room(1, 'home', 'here'), room(2, 'shop', 'here'), room(3, 'garden', { waits: { until: 1900000000000 } })] }),
  remove: () => ({ login: 'removed', missed: ['client'] }),
};
const fetch = async (path, { body }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '').split('?')[0];
  const sent = body && JSON.parse(body);
  let [code, reply] = [200, null];
  if (name === 'status') reply = { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status };
  if (name === 'history') reply = [];
  if (name === 'inbox') reply = { items: [], more: false };
  if (name === 'asks/login') {
    asked.push(sent);
    const isWrong = sent.password !== undefined && sent.password !== RIGHT;
    [code, reply] = isWrong ? [409, { code: 'pair.rejected', message: 'that is not the password', why: 'w', fix: 'f' }] : [200, (own[sent.ask] || (() => ({ login: 'state' })))()];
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
for (const file of ['more', 'own']) run(`(() => { ${listed(`src/${file}.rs`)} })()`);
const settled = () => new Promise((ok) => { setTimeout(ok, 30); });
const show = (more = {}) => {
  context.given = { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status: { ...status, login: { ...login, ...more } } };
  status.login = context.given.status.login;
  run('applyStatus(given); state.phase = "ready"; state.connection = "online"; state.overlay = null; notices.done = null');
};
const settings = () => run("h('div', null, ownScript.made.settings())");
const sheet = () => run("h('div', null, state.overlay && overlayView(state.overlay))");
const button = (tree, name) => tree.all.find((node) => node.attributes.type === 'button' && (node.attributes['aria-label'] || node.text.trim()) === name) || assert.fail(`no button "${name}" in ${tree.text}`);
const press = async (tree, name) => { button(tree, name).onclick(); await settled(); };
const write = (values) => { context.values = values; run('Object.assign(state.overlay, values)'); };
const has = (tree, ...texts) => { for (const text of texts) assert.ok(tree.text.includes(text), `${text} in ${tree.text}`); };
const plain = (value) => JSON.parse(JSON.stringify(value));
const last = () => plain(asked.at(-1));
show();
await settled();

// A machine goes everywhere, and what was typed is gone after a wrong try.
has(settings(), 'Your machines', 'laptop', 'This machine', 'murmur setup');
await press(settings(), 'Remove laptop everywhere');
has(sheet(), 'Remove laptop everywhere?', 'This is done on desk.');
assert.equal(button(sheet(), 'Remove everywhere').attributes['aria-disabled'], 'true');
write({ password: 'a guess' });
await press(sheet(), 'Remove everywhere');
has(sheet(), 'that is not the password');
assert.equal(run('state.overlay.password'), '');
write({ password: RIGHT });
await press(sheet(), 'Remove everywhere');
assert.deepEqual(last(), { ask: 'remove', machine: 'laptop', password: RIGHT });
has(sheet(), 'laptop left all your machines and rooms', 'In the room client', 'Change the password');

// This machine joins the others with both passwords, and then comes into their rooms.
show({ others: ['tablet'] });
await press(settings(), 'Take its password: tablet has another password');
has(sheet(), 'Join your other machines', 'laptop');
write({ password: RIGHT });
assert.equal(button(sheet(), 'Join').attributes['data-tip'], 'Enter the password of this machine first');
write({ current: 'the one of here' });
await press(sheet(), 'Join');
assert.deepEqual(plain(asked.at(-2)), { ask: 'join', through: '100.64.0.7:47800', machine: 'desk', password: RIGHT, current: 'the one of here' });
has(sheet(), 'Rooms on desk', 'This machine is in it', 'Its machines are off now');
run('state.overlay.rooms.slice(1).forEach(({ id }) => state.overlay.wanted.add(hex(id)))');
await press(sheet(), 'Come in');
assert.deepEqual(last(), { ask: 'enter', rooms: [2, 3].map((id) => new Array(16).fill(id)), password: RIGHT });
has(sheet(), 'Comes in by itself', 'Done');

// A forgotten one: both fields must be the same, and anybody can stop it.
show({ forgotten: [{ machine: 'laptop', counts_at: 1900000000000 }], is_behind: true, guessed: { machine: 'laptop', from: '192.0.2.7', at: 1899913600000 } });
has(settings(), 'Somebody tries passwords on laptop', 'The last wrong one came from 192.0.2.7');
has(run("h('div', null, needsLook())"), 'Somebody tries passwords on laptop', 'A new password was chosen on laptop', 'Your password changed on another machine');
await press(settings(), 'Stop it: A new password was chosen on laptop');
assert.deepEqual(last(), { ask: 'stop' });
await press(settings(), 'Enter it: Your password changed on another machine');
write({ password: RIGHT });
await press(sheet(), 'Continue');
assert.deepEqual(last(), { ask: 'in', password: RIGHT });
assert.equal(run('state.overlay'), null);
show();
settings();
run("state.menu = null");
button(settings(), 'Change the password').onclick();
run("state.menu.choose('forgot')");
write({ password: 'a much better one', repeated: 'a much better' });
assert.equal(button(sheet(), 'Choose').attributes['data-tip'], 'The two passwords differ');
write({ repeated: 'a much better one' });
await press(sheet(), 'Choose');
assert.deepEqual(last(), { ask: 'forgot', new: 'a much better one' });
assert.match(run('notices.done.text'), /counts in 24 hours/);

// If the sheet was closed before the answer came, that is told as any other result.
await press(settings(), 'Remove laptop everywhere');
write({ password: RIGHT });
button(sheet(), 'Remove everywhere').onclick();
run('closeOverlay()');
await settled();
assert.equal(run('state.overlay'), null);
assert.match(run('notices.done.text'), /left all your machines/);

// Who was only invited has none yet, and can choose one.
show({ has_password: false, machines: [] });
has(settings(), 'None yet', 'You were only invited to rooms so far');
assert.equal(button(settings(), 'Choose the rooms of desk').attributes['data-tip'], 'Choose a password first');
