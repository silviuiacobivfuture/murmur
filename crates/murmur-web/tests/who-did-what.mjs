// Who did what to tasks: from the list of tasks to the history of one agent.
// `murmur-window/tests/finding.rs` does the same in the window. The daemon is imitated.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { counted, quiet } from './quiet.mjs';

class Node {
  constructor(name, data) { Object.assign(this, { nodeName: name, data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  hasAttribute(name) { return name in this.attributes; }
  addEventListener() {}
  cloneNode() { return this; }
  remove() {}
  focus() {}
  scrollIntoView() {}
  getBoundingClientRect() { return { top: 0 }; }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(''); }
  get all() { return [this, ...this.kids.flatMap((kid) => kid.all)]; }
}
const asked = [];
const answers = {};
const later = () => new Promise((ok) => { setTimeout(ok, 2); });
const settled = () => quiet(8);
const fetch = async (path, { body, signal }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '');
  const read = body && JSON.parse(body);
  if (!['status', 'inbox', 'history'].includes(name)) asked.push([name, read]);
  await later();
  if (signal && signal.aborted) throw new Error('aborted');
  const [status, reply] = (answers[name] || (() => [204]))(read);
  return { status, ok: status < 300, headers: { get: () => null }, text: async () => (reply ? JSON.stringify(reply) : '') };
};
const storage = () => ({ kept: [], getItem: () => null, setItem(name, value) { this.kept.push(value); }, removeItem() {} });
const context = vm.createContext({
  Node, URL, console, fetch: counted(fetch), AbortController, AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout,
  document: {
    hidden: false, activeElement: new Node('BODY'), addEventListener() {}, querySelector: () => null,
    createElement: (name) => new Node(name), createElementNS: (_, name) => new Node(name), createTextNode: (data) => new Node('#text', data),
    getElementById: () => new Node('DIV'), documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node('BODY'),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const text = (paths) => paths.map((path) => fs.readFileSync(path, 'utf8')).join('\n');
vm.runInContext(text(listed('src/assets.rs').slice(0, -1)), context);
const run = (code) => vm.runInContext(code, context);
const drawn = (code) => run(`h('div', null, ${code})`);
context.draw = () => {};
context.trail = [];
const nameOf = (node) => node.attributes['aria-label'] || node.text;
const find = (tree, name) => tree.all.find((node) => node.nodeName === 'button' && nameOf(node) === name) || assert.fail(`no button "${name}" in ${tree.text}`);
const press = (tree, name) => {
  const { onclick } = find(tree, name);
  assert.ok(onclick, `"${name}" cannot be pressed: ${find(tree, name).attributes['data-tip']}`);
  return onclick();
};
const sent = () => asked.splice(0).filter(([path]) => path === 'asks/find').map(([, body]) => body);

const api = { agent: 'api', machine: 'desk' };
const agent = (name) => ({ name, title: '', status: 'idle', policy: { policy: 'ask', source: 'default' } });
const machine = (id, name, agents) => ({ id: [id], name, online: true, is_this: id === 1, agents: agents.map(agent) });
context.given = {
  room: 'home', version: '0.9.0', problems: [], transfers: [], phones: [], approvals: [], questions: [], lead: api, pin_set: false,
  machines: [machine(1, 'desk', ['api']), machine(2, 'laptop', ['web'])],
  settings: { agents: [], tasks: true, finisher: 'reviewer', lead_begins: false, projects: [{ id: 'p1', key: 'SHOP', name: 'Shop', review: null, open: 0 }] },
  plane: { at: Date.now(), unsent: 0, problem: null, account: { id: 'u1', name: 'Ann' } },
  tasks: [], proposals: [],
};
run('state.phase = "ready"; state.connection = "online"; state.status = given; state.unlocked = false');
for (const part of ['extra', 'seek']) vm.runInContext(`(() => {\n${text(listed(`src/${part}.rs`))}\n})()`, context);
context.toggleMenu = (menu) => { context.menu = menu; };

const line = (by, what, at) => ({ id: { author: [1], sequence: at }, at: { millis: Date.now() - at }, kind: 'task', by: { by: 'agent', agent: by }, machine: by.machine, what, task: 'SHOP-9' });
answers['asks/find'] = ({ agent: whose }) => [200, { reply: 'past', next: null, lines: whose && whose.agent === 'web' ? [] : [line(api, 'set the priority of “Cards”: high', 10)] }];

const did = () => drawn('seekScript.made.view()');
press(drawn('extra.made.list()'), 'Who did what');
await settled();
did();
await settled();
assert.deepEqual(sent(), [{ ask: 'past', kind: 'task', before: null, limit: 40 }]);
for (const said of ['Show: Tasks', 'By: Everybody', 'api', 'set the priority of “Cards”: high', 'SHOP-9']) assert.ok(did().text.includes(said), said);

// One agent, who did nothing.
press(did(), 'By: Everybody');
assert.deepEqual(run('menu.options.map(([value]) => value).join()'), ',api@desk,web@laptop');
run("menu.choose('web@laptop')");
did();
await settled();
assert.deepEqual(sent(), [{ ask: 'past', kind: 'task', agent: { agent: 'web', machine: 'laptop' }, before: null, limit: 40 }]);
assert.ok(did().text.includes('This agent did nothing of this kind in this room.'));

// The way in from the palette begins with everybody again.
run("openSeekView(null, 'did')");
did();
await settled();
assert.deepEqual(sent(), [{ ask: 'past', kind: 'task', before: null, limit: 40 }]);
