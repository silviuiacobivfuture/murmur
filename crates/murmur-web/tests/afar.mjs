// The settings of a machine, from the page: what is sent, what is asked first, and that
// nothing is sent to a machine that nobody opened.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener() {}
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join('\n'); }
}
const asked = [];
const allowed = new Set(['desk']);
let refusal = null;
let atLogin = { enabled: true, problem: null };
const settings = (control) => ({
  result: 'settings', control, starts: 'no', ssh: 'paused', popups: 'simple', fast_sending: false, update_check: true, always_ask: false,
  storage: { kept: 1, bytes: 2, disk_free: 3, disk_total: 4, limits: { messages: 10000, clips: 200, bytes: null }, received: 5, files: { space: 5e9, automatic: 1e8 } },
  default_password: true, default_pin: false, page: null, phones: [], rooms: [{ id: 'a1', name: 'main', machines: 2, is_shared: true }], nets: null,
  local: { cursor: 'files', terminal: null, keys: null, at_login: atLogin },
});
function answer(path, body) {
  if (!path.endsWith('asks/control')) return [200, null];
  asked.push(body);
  if (body.ask === 'look') return [200, settings(allowed.has(body.machine) ? 'yes' : 'no')];
  const there = (answer) => [200, { result: 'done', answer }];
  const { request, ask, key } = body.change || {};
  if (refusal && body.ask === 'do') return [409, refusal];
  if (ask === 'find_claudes') return there({ reply: 'claudes', claudes: [{ claude_session: 's1', title: 'Price list', folder: '/home/dev/prices', is_open: true, agent: null }] });
  if (request === 'plane' && ask === 'check') return key === 'good' ? there({ reply: 'plane_check', version: '1', account: { id: 'u', name: 'murmur' }, projects: [{ id: 'p', key: 'SHOP', name: 'Shop', writes: true }], people: [], findings: [] }) : [409, { code: 'plane.key', message: 'Plane does not accept this key', why: 'w', fix: 'f' }];
  if (body.ask === 'permits') return [200, { result: 'permits', machines: [] }];
  if (body.change && body.change.request === 'leave' && !body.sure) return [200, { result: 'warns', lines: ['Its agents leave the room too.'] }];
  if (ask === 'at_login' && !body.change.enabled && !body.sure) return [200, { result: 'warns', lines: ['This does not stop it.'] }];
  if (body.change && body.change.request === 'set_popups') return [200, { result: 'waits', id: '1' }];
  return [200, { result: 'done', answer: { reply: 'done' } }];
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const context = vm.createContext({
  Node, URL, console, AbortSignal: {}, setInterval() {}, setTimeout() {}, clearTimeout() {},
  fetch: async (path, { body } = {}) => {
    const [status, reply] = answer(path, body && JSON.parse(body));
    return { status, ok: status < 300, headers: { get: () => null }, text: async () => JSON.stringify(reply) };
  },
  document: {
    hidden: false, activeElement: { nodeName: 'BODY' }, addEventListener() {}, querySelector: () => ({}), createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
context.trail = [];
const run = (code) => vm.runInContext(code, context);
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const main = listed('src/assets.rs').filter((path) => path !== 'page/start.js');
run(main.map((path) => fs.readFileSync(path, 'utf8')).join('\n'));
run(`(() => { ${listed('src/machines.rs').filter((path) => !path.includes('/terminal/')).map((path) => fs.readFileSync(path, 'utf8')).join('\n')}
Object.assign(window, { afarPart, setThere, afarEdit, policyReach, moreAgents }); })()`);
// The map waits for its style, which nobody loads here.
for (const file of ['sheets', 'more', 'plane', 'map']) run(`(() => { ${listed(`src/${file}.rs`).map((path) => fs.readFileSync(path, 'utf8')).join('\n').replace(/^await [^]*?^\}\);$/m, '')} })()`);
run(`draw = () => {}; load = async () => {};
state.phase = 'ready'; state.connection = 'online'; state.unlocked = true;
state.status = { pin_set: true, machines: [['desk', true], ['laptop', false]].map(([name, is_this], id) => ({ id: [id], name, is_this, online: true, agents: [] })), rooms: [], humans: [] };`);
const settled = () => new Promise((ok) => { setTimeout(ok, 5); });
const shown = () => run("h('div', null, state.overlay.view(state.overlay))").text;

const desk = 'machines()[0]';
const settled2 = async () => { await settled(); await settled(); };
const part = (which) => run(`h('div', null, afarPart(machines()[${which}]))`);
const press = (node, name) => {
  const find = (one) => ((one.attributes || {})['aria-label'] === name ? one : (one.kids || []).map(find).find(Boolean));
  return find(node);
};
const done = () => asked.filter(({ ask }) => ask === 'do');
const all = (node, test) => [node, ...(node.kids || []).flatMap((kid) => all(kid, test))].filter((one) => one && test(one));

part(0);
await settled2();
assert.match(part(0).text, /Default password for new rooms/);
assert.match(part(0).text, /There is no desktop on this machine/);
assert.match(part(0).text, /Paused, because the PIN of the room changed/);
assert.ok(press(part(0), 'Allow again: Open a terminal'));

// One that is away gets it later, and the page says so.
run(`setThere(${desk}, { request: 'set_popups', popups: 'off' }, 'Notifications changed')`);
await settled2();
assert.deepEqual(JSON.parse(JSON.stringify(done())), [{ ask: 'do', machine: 'desk', change: { request: 'set_popups', popups: 'off' }, sure: false }]);
assert.match(run('notices.done.text'), /desk is away\. It gets this when it is back/);

// What ends something is asked twice.
run(`setThere(${desk}, { request: 'leave' }, 'Left the room', { room: 'a1' })`);
await settled2();
assert.match(shown(), /Leave the room on desk\?/);
assert.match(shown(), /Its agents leave the room too/);
run('state.overlay.run()');
await settled2();
assert.deepEqual(done().slice(1).map(({ sure, room }) => [sure, room]), [[false, 'a1'], [true, 'a1']]);

// A form says what is missing, and sends nothing until then.
run(`state.overlay = afarEdit(${desk}, 'default', { kept: 'password', isSet: true })`);
shown();
run("state.overlay.values = ['long enough words', 'other words', 'x']");
shown();
run('state.overlay.submit()');
assert.equal(done().length, 3);
run("state.overlay.values = ['long enough words', 'long enough words', 'old']");
shown();
run('state.overlay.submit()');
await settled2();
assert.deepEqual(JSON.parse(JSON.stringify(done()[3].change)), { request: 'defaults', ask: 'password', new: 'long enough words', current: 'old' });
assert.equal(run('state.overlay'), null);

// Nobody opened the other one, so it is not asked. The yes comes first.
part(1);
await settled2();
run("setThere(machines()[1], { request: 'set_popups', popups: 'off' }, 'Notifications changed')");
await settled2();
assert.equal(done().length, 4);
assert.equal(run('state.overlay.kind'), 'permit');

// The policy of a machine is for new agents only, if each of its agents has its own.
const reach = (source) => run(`policyReach({ agents: [{ policy: { source: '${source}' } }] })`);
assert.ok(reach('agent').includes('for new agents'));
assert.equal(reach('machine'), 'for agents without their own');

// At login or not. Off is asked twice, and what cannot do it says why.
const before = done().length;
const offs = (node) => all(node, (one) => one.onclick && one.text.trim() === 'Off');
assert.match(part(0).text, /Start murmur at login\s+If this is off, the machine is away after a restart/);
offs(part(0))[5].onclick();
await settled2();
assert.match(shown(), /Do not start murmur at login on desk\?[^]*This does not stop it/);
run('state.overlay.run()');
await settled2();
assert.deepEqual(JSON.parse(JSON.stringify(done().slice(before).map(({ change, sure }) => [change, sure]))), [false, true].map((sure) => [{ request: 'local', ask: 'at_login', enabled: false }, sure]));
atLogin = { enabled: false, problem: { code: 'service.unsupported', message: 'murmur cannot run as a service here', why: 'the `systemctl` command was not found', fix: 'f' } };
run(`setThere(${desk}, { request: "local", ask: "cursor", shows: "off" }, "Badge changed")`);
await settled2();
assert.match(part(0).text, /This machine cannot do it[^]*systemctl/);

// A whole code for another Human, as murmur-proto writes it.
function invitation() {
  const bytes = [0, 1, 2, 3, 4, 5, 6, 7];
  const sum = bytes.reduce((all, byte) => [...Array(8)].reduce((one) => ((one << 1) ^ (one & 0x8000 ? 0x1021 : 0)) & 0xffff, all ^ (byte << 8)), 0xffff);
  const bits = [...bytes, sum >> 8, sum & 0xff].map((byte) => byte.toString(2).padStart(8, '0')).join('');
  return `murmur-${bits.match(/.{5}/g).map((five) => '0123456789abcdefghjkmnpqrstvwxyz'[parseInt(five, 2)]).join('')}`;
}

// What a machine does besides its settings: its page leads to the sheets that are there.
allowed.add('laptop');
run(`state.overlay = null; Object.assign(state.status, {
  room: 'main', lead: null, roles: { main: { machine: 'desk' }, order: [] }, tasks: [], plane: null, settings: { tasks: false, lacks: [], agents: [], projects: [] }, questions: [], approvals: [],
  humans: [{ is_you: true, is_owner: true, name: 'ann', machines: [] }], rooms: [{ id: 'a1', name: 'main', is_own: true, is_shown: true, machines: 2, online: 2 }, { id: 'b2', name: 'shop', is_own: true, is_shown: false, machines: 2, online: 2, members: [] }] });
const policy = { policy: 'ask', source: 'default' };
state.status.machines[1].agents = [{ name: 'web', title: 'Website', status: 'idle', activity: '', folder: '/w', since: 1, policy }];
state.view = 'Machine';`);
run('setThere(machines()[1], { request: "local", ask: "check" }, "Checked")');
await settled2();
const click = async (node, name) => {
  const found = all(node, (one) => one.attributes && (one.attributes['aria-label'] === name || one.text.trim() === name) && one.onclick)[0];
  assert.ok(found, `${name} in ${node.text}`);
  found.onclick();
  await settled2();
};
const overlay = () => run("h('div', null, (state.overlay.view || sheets.made.acceptView)(state.overlay))");
const more = () => run("h('div', null, moreAgents(machines()[1]))");
const last = () => JSON.parse(JSON.stringify(asked.at(-1)));

// Moving an agent: the one sheet that is there for it.
await click(more(), 'Move an agent of this machine to another room');
assert.deepEqual(JSON.parse(JSON.stringify(run('state.menu.options'))), [['web@laptop', 'Website', 'web']]);
run("state.menu.choose('web@laptop')");
await settled2();
assert.match(overlay().text, /Move Website to which room\?/);

// Claude sessions of that machine alone.
await click(more(), 'Add Claude sessions');
overlay();
await settled2();
assert.match(overlay().text, /These are the Claude sessions of laptop\.[^]*Price list/);
assert.deepEqual(last(), { ask: 'do', machine: 'laptop', change: { request: 'arrange', ask: 'find_claudes' } });
run("state.overlay.taken.add('s1')");
overlay();
run('state.overlay.submit(true)');
await settled2();
assert.equal(done().at(-1).machine, 'laptop');
assert.equal(done().at(-1).change.request, 'enable_agent');
run("state.status.machines[1].online = false");
assert.ok(all(more(), (one) => one.attributes && one.attributes['data-tip'] === 'laptop is offline').length);
run("state.status.machines[1].online = true");

// An invitation is accepted there. Its code is sent once, and never kept for the PIN.
await click(part(1), 'Accept an invitation');
assert.match(overlay().text, /Accept an invitation on laptop/);
const sentBefore = done().length;
run("state.overlay.code = 'murmur-cut'");
overlay();
run('state.overlay.submit()');
assert.equal(done().length, sentBefore);
const CODE = invitation();
run(`state.overlay.code = '${CODE}'`);
overlay();
refusal = { code: 'control.locked', message: 'this action needs your PIN', why: 'w', fix: 'f' };
run('state.overlay.submit()');
await settled2();
assert.equal(run('state.overlay.kind'), 'accept');
assert.match(overlay().text, /[Tt]his action needs your PIN/);
refusal = null;
run('state.overlay.submit()');
await settled2();
assert.deepEqual(JSON.parse(JSON.stringify(done().at(-1))), { ask: 'do', machine: 'laptop', change: { request: 'accept_invitation', code: CODE, machine: 'laptop', own: false, another: true }, sure: false });
assert.equal(run('state.overlay'), null);
assert.match(run('notices.done.text'), /Joined the room on laptop/);

// The shared room is this one's too, so its invitation is made with the sheet of the room.
await click(part(1), 'More for the room main');
run("state.menu.choose('Invite somebody')");
await settled2();
assert.equal(run('state.overlay.kind'), 'invite');
run('state.overlay = null; state.menu = null');

// The key of Plane, only with tasks. It goes to that machine and nowhere else.
assert.doesNotMatch(part(1).text, /Key of Plane/);
run("state.status.settings.tasks = true; state.status.plane = { address: 'https://plane.example.com', workspace: 'shop', account: { name: 'murmur' }, keepers: ['desk'] }");
assert.match(part(1).text, /Your main machine desk asks Plane, so it needs the key/);
assert.ok(press(part(0), 'Replace: Key of Plane'));
await click(part(1), 'Set: Key of Plane');
assert.equal(run('state.view'), 'Plane');
const plane = () => run("h('div', null, planeScript.made.view())");
const type = (text) => {
  const [field] = all(plane(), (one) => one.attributes && one.attributes.id === 'plane-key' || one.id === 'plane-key');
  Object.assign(field, { value: text });
  field.oninput({ target: field });
};
assert.match(plane().text, /Key of Plane on laptop[^]*This machine does not keep it[^]*It is kept encrypted on laptop, and nowhere else/);
type('bad');
await click(plane(), 'Look what it opens');
assert.match(plane().text, /Plane does not accept this key/);
type('good');
await click(plane(), 'Look what it opens');
assert.match(plane().text, /The key is that of\s+murmur/);
await click(plane(), 'Connect');
const connect = JSON.parse(JSON.stringify(done().at(-1)));
assert.deepEqual([connect.machine, connect.change.ask, connect.change.key, connect.change.workspace], ['laptop', 'connect', 'good', 'shop']);
assert.match(run('notices.done.text'), /laptop has the key of Plane/);
assert.notEqual(run('state.view'), 'Plane');

// Before its first values are there, the page of a machine keeps their room. What is in
// it is invented: nobody reads or reaches it, and nothing of it is ever sent.
run("closeOverlay(); state.view = 'Machine'; state.machine = hex(machines()[0].id); machines()[0].facts = { version: '0.7.0' }");
context.document.getElementById = () => null;
const early = run("h('div', null, machinesScript.made.machinePage())");
const ghosts = all(early, (node) => (node.attributes || {}).class === 'ghost-body');
assert.ok(ghosts.length >= 5, String(ghosts.length));
assert.ok(ghosts.every(({ attributes }) => attributes['aria-hidden'] === 'true' && 'inert' in attributes));
assert.ok(ghosts.some((node) => /Temperature/.test(node.text)) && ghosts.some((node) => /Warn me/.test(node.text)));
const sent = asked.length;
ghosts.flatMap((node) => all(node, (one) => /^limit-/.test((one.attributes || {}).id || ''))).forEach((one) => one.onclick && one.onclick());
await settled2();
assert.equal(asked.length, sent);
