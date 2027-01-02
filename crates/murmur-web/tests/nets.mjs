// The one list of nets, and moving a room, as the page shows and asks for them. The server
// is imitated: it notes what is asked.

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
const ROOM = 'a'.repeat(32);
const status = {
  version: '0.9.0', room: 'shop', pin_set: true, lead: null, transfers: [], phones: [], questions: [], approvals: [], changes: [], removed_talks: [], humans: [], invitations: [], popups: 'simple',
  login: { has_password: true, machines: [{ name: 'desk', is_this: true, online: true }, { name: 'laptop', is_this: false, online: true }] },
  machines: [{ id: [1], name: 'desk', online: true, is_this: true, facts: null, round_trip_micros: null, queued: 0, agents: [] }],
  rooms: [{ id: ROOM, name: 'shop', is_own: true, is_shown: true, has_page: true, machines: 1, online: 1, waiting: 0, agents: [], pin_set: true }],
  settings: { purpose: { text: '' }, done: { text: '' }, rules: { text: '' }, language: 'en', approval: 'ask', tasks: false, projects: [], finisher: 'you', agents: [], lacks: [] },
};
const RIGHT = 'correct horse battery';
const net = (name, on, ...machines) => ({ name, id: { server: `https://${name}.example`, tailnet: `${name}.net` }, rooms: on, machines });
const on = (name, state, more) => ({ name, is_this: name === 'desk', online: true, state, ...more });
const list = {
  login: 'nets',
  nets: [
    net('home', [{ id: ROOM, name: 'shop', is_here: true }], on('desk', 'active'), on('laptop', 'active')),
    net('work', [], on('desk', 'signed_in'), on('laptop', 'not_told'), on('attic', 'signed_in', { online: false, seen: 1700000000000 })),
  ],
  new: [
    { net: { tailnet: 'club.net', server: 'https://club.example' }, machines: ['laptop'] },
    { net: { tailnet: 'flat.net' }, machines: ['laptop'] },
  ],
};
const preview = ({ stay }) => ({
  login: 'net_preview', room: 'shop', id: ROOM, from: 'home', to: 'work', mark: `m${stay.length}`,
  machines: [
    { name: 'desk', is_this: true, agents: ['api'], fate: 'moves', loses: [] },
    { name: 'laptop', is_this: false, agents: [], fate: stay.length ? 'stays' : 'moves', loses: stay.length ? [] : ['studio'] },
    { name: 'attic', is_this: false, agents: [], fate: 'off', loses: [], seen: 1700000000000 },
  ],
});
const asked = [];
const changes = {
  move_room: () => {
    list.moving = { room: 'shop', to: 'work', at: 5, is_over: true, back: 'home', machines: [{ name: 'desk', is_this: true, state: 'there' }, { name: 'laptop', is_this: false, state: 'went_back' }, { name: 'attic', is_this: false, state: { left: 'off' } }] };
  },
  move_back: () => { list.moving = { ...list.moving, to: 'home', back: undefined }; },
};
const fetch = async (path, { body }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '').split('?')[0];
  const sent = body && JSON.parse(body);
  let [code, reply] = [200, null];
  if (name === 'status') reply = { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status };
  if (name === 'history') reply = [];
  if (name === 'inbox') reply = { items: [], more: false };
  if (name === 'nets' && !sent) reply = { trusted: [], room: null, active: null, found: [] };
  if (name === 'nets' && sent) {
    asked.push(sent);
    if (sent.password !== RIGHT) [code, reply] = [409, { code: 'pair.rejected', message: 'that is not the password', why: 'w', fix: 'f' }];
    else (changes[sent.change.change] || (() => {}))();
  }
  if (name === 'asks/login') {
    if (sent.ask !== 'nets') asked.push(sent);
    reply = sent.ask === 'net_preview' ? preview(sent) : list;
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
run(`(() => { ${listed('src/nets.rs')} })()`);
const settled = () => new Promise((ok) => { setTimeout(ok, 30); });
context.given = { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status };
run('applyStatus(given); state.phase = "ready"; state.connection = "online"; state.overlay = null; notices.done = null');
const settings = () => run("h('div', null, netScript.made.settings())");
const sheet = () => run("h('div', null, state.overlay && overlayView(state.overlay))");
const button = (tree, name) => tree.all.find((node) => node.attributes.type === 'button' && (node.attributes['aria-label'] || node.text.trim()) === name) || assert.fail(`no button "${name}" in ${tree.text}`);
const press = async (tree, name) => { button(tree, name).onclick(); await settled(); };
const write = (values) => { context.values = values; run('Object.assign(state.overlay, values)'); };
const shows = (tree, ...texts) => { for (const text of texts) assert.ok(tree.text.includes(text), `${text} in ${tree.text}`); };
const last = () => JSON.parse(JSON.stringify(asked.at(-1)));
const isOff = (tree, name) => button(tree, name).attributes['aria-disabled'] === 'true';
await settled();
settings();
await settled();
await settled();

// Each machine on each net, also those that are off or say nothing.
shows(settings(), 'home', 'work', 'desk (this machine)', 'active now', 'signed in', 'unknown', 'sudo tailscale set --operator', 'off, seen', 'It was signed in', 'Rooms: shop', 'No room is on it.');
assert.ok(!/group/i.test(settings().text), 'never this word');
assert.ok(isOff(settings(), 'Remove the net home'), 'a room is on it');

// A new net: add it once, or ignore it. One whose server is unknown waits.
shows(settings(), 'New net found on laptop', 'club.net', 'flat.net');
assert.ok(isOff(settings(), 'Add the net flat.net'));
await press(settings(), 'Ignore the net flat.net');
assert.deepEqual(last(), { ask: 'ignore_net', net: { tailnet: 'flat.net' } });
await press(settings(), 'Add the net club.net');
assert.ok(isOff(sheet(), 'Add'), 'it needs a name');
write({ name: ' club ', password: RIGHT });
await press(sheet(), 'Add');
assert.deepEqual(last(), { change: { change: 'add_found', net: { server: 'https://club.example', tailnet: 'club.net' }, name: 'club' }, password: RIGHT });

// A move: first what it does, and nothing is changed by looking.
context.room = ROOM;
run("netScript.made.move(room, 'work')");
await settled();
assert.deepEqual(last(), { ask: 'net_preview', room: ROOM, net: 'work', stay: [] });
shows(sheet(), 'Move shop to work?', 'The room is on home now', 'Agents: api', 'It cannot reach these rooms then: studio', 'cannot be asked', '1 machine does not come', 'SSH');
assert.ok(isOff(sheet(), 'Move room'), 'the password is missing');
await press(sheet(), 'Leave out laptop');
assert.deepEqual(last().stay, ['laptop']);
shows(sheet(), 'stays, because you left it out', '2 machines do not come', 'alone in the room');
await press(sheet(), 'Take along laptop');
write({ password: 'wrong' });
await press(sheet(), 'Move room');
shows(sheet(), 'that is not the password');
assert.equal(run('state.overlay.password'), '', 'it is not kept');
write({ password: RIGHT });
await press(sheet(), 'Move room');
assert.deepEqual(last(), { change: { change: 'move_room', room: ROOM, net: 'work', stay: [], mark: 'm0' }, password: RIGHT });
shows(sheet(), 'The room shop moved to work', 'is there', 'did not come in time, and went back', 'murmur net use work');
run('closeOverlay()');

// And back, once.
await press(settings(), 'Take it back to home');
shows(sheet(), 'Take the room back to home?');
write({ password: RIGHT });
await press(sheet(), 'Take it back');
assert.deepEqual(last(), { change: { change: 'move_back' }, password: RIGHT });
run('closeOverlay()');
assert.ok(!settings().text.includes('Take it back'));
