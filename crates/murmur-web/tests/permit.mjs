// The one yes for what the other machines may do on a machine: what it says, what it
// sends, and what is there again after it.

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
const terms = { control: ['Your phone can change the settings of desk.'], starts: ['Your phone can start Claude on desk.', 'Agents can start only in folders where your agents worked before.'], ssh: ['Your phone can open a terminal on desk.'] };
const permits = (machine, isThis) => ({ machine, is_this: isThis, parts: ['control', 'starts', 'ssh'].map((part) => ({ part, allowed: 'no', terms: terms[part].map((text) => text.replace('desk', machine)) })) });
function answer(path, body) {
  if (!path.endsWith('asks/control')) return [200, null];
  asked.push(body);
  if (body.ask === 'permits') return [200, { result: 'permits', machines: [permits('desk', true), permits('laptop', false)] }];
  if (body.machine === 'laptop' && body.password !== 'right') return [400, { code: 'proof.wrong_password', message: 'that is not the password', why: 'w', fix: 'f' }];
  return [200, { result: 'permitted', parts: body.parts.map((part) => ({ part })) }];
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
const run = (code) => vm.runInContext(code, context);
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const main = listed('src/assets.rs').filter((path) => path !== 'page/start.js');
run(main.map((path) => fs.readFileSync(path, 'utf8')).join('\n'));
run(`(() => { ${listed('src/machines.rs').filter((path) => !path.includes('/terminal/')).map((path) => fs.readFileSync(path, 'utf8')).join('\n')} })()`);
run(`draw = () => {}; load = async () => {};
state.phase = 'ready'; state.connection = 'online'; state.unlocked = true;
state.status = { pin_set: true, machines: [['desk', true], ['laptop', false]].map(([name, is_this], id) => ({ id: [id], name, is_this, online: true, agents: [] })), rooms: [], humans: [] };`);
const settled = () => new Promise((ok) => { setTimeout(ok, 5); });
const shown = () => run("h('div', null, state.overlay.view(state.overlay))").text;
const sent = () => asked.filter(({ ask }) => ask === 'permit');

// It opens above another dialog, with the part that is needed.
run("var below = { kind: 'below', view: () => [] }; state.overlay = below; var came = 0; openPermit('desk', 'starts', () => { came += 1; })");
await settled();
assert.match(shown(), /Allow your other machines to work on desk\?/);
assert.match(shown(), /start Claude on desk/);
assert.doesNotMatch(shown(), /Murmur password/);
run('state.overlay.submit()');
await settled();
assert.deepEqual(sent().map(({ machine, parts, folders }) => [machine, parts, folders]), [['desk', ['starts'], undefined]]);
assert.ok(run('state.overlay === below && came === 1'), 'the dialog below is there again');

// A cancel leads back as well, and opens nothing.
run("openPermit('desk', 'ssh')");
await settled();
run('closeOverlay()');
assert.ok(run('state.overlay === below') && sent().length === 1);

// Another machine wants the password. A wrong one is told, and the dialog stays.
run("state.overlay = null; openPermit('laptop')");
await settled();
assert.match(shown(), /Murmur password/);
run("state.overlay.submit(); state.overlay.password = 'wrong'; h('div', null, state.overlay.view(state.overlay)); state.overlay.submit()");
await settled();
assert.match(shown(), /that is not the password/);
assert.equal(run('state.overlay.password'), '');

// All machines at once, in every folder.
run("Object.assign(state.overlay, { onAll: true, anyFolder: true, password: 'right' }); h('div', null, state.overlay.view(state.overlay))");
assert.match(shown(), /Agents can start in every folder/);
assert.match(shown(), /change the settings of each of them/);
run('state.overlay.submit()');
await settled();
assert.deepEqual(sent().slice(-2).map(({ machine, parts, folders }) => [machine, parts.length, folders.any]), [['desk', 3, true], ['laptop', 3, true]]);
assert.ok(run('state.overlay === null'));

// The PIN comes first. Without it nothing opens.
run("state.unlocked = false; state.overlay = below; openPermit('desk')");
assert.equal(run('state.overlay.kind'), 'pin');
run('closeOverlay()');
assert.ok(run('state.overlay === below'));
process.exit(0);
