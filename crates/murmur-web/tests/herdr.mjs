// Runs the layout herdr against an invented room, with a stand-in for the
// browser and the server: keys, buttons, the arrangement and what is asked.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const elements = new Map();
class Node {
  constructor(data, tag) {
    Object.assign(this, { data, tag, kids: [], attributes: {}, dataset: {}, isConnected: true, style: { setProperty(name, to) { this[name] = to; } } });
  }
  append(...kids) { this.kids.push(...kids); }
  replaceChildren(...kids) { this.kids = kids; }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  hasAttribute(name) { return name in this.attributes; }
  addEventListener() {}
  cloneNode() { return this; }
  closest() { return null; }
  focus() { context.document.activeElement = this; }
  querySelectorAll() { return []; }
  get id() { return this.attributes.id; }
  get nodeName() { return (this.tag || '').toUpperCase(); }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(' '); }
  all(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.all(matches))]; }
}
const kept = new Map();
const listeners = {};
const store = { getItem: (key) => kept.get(key) ?? null, setItem: (key, to) => kept.set(key, to), removeItem: (key) => kept.delete(key) };
const body = new Node(undefined, 'body');
const context = vm.createContext({
  Node, URL, console, setInterval() {}, setTimeout, clearTimeout, AbortController, AbortSignal, requestAnimationFrame() {},
  localStorage: store, sessionStorage: store, getSelection: () => '',
  document: {
    hidden: false, activeElement: body, body, head: new Node(undefined, 'head'), documentElement: new Node(undefined, 'html'),
    createElement: (tag) => new Node(undefined, tag), createElementNS: (_, tag) => new Node(undefined, tag), createTextNode: (data) => new Node(data),
    getElementById: (id) => (id.startsWith('herdr') ? null : elements.get(id) || (/^(feed|prompt|asked|hd)-/.test(id) ? null : elements.set(id, new Node(undefined, 'div')).get(id))),
    addEventListener(name, run) { (listeners[name] ||= []).push(run); }, querySelector: () => new Node(), querySelectorAll: () => [],
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {},
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', href: 'https://desk.example/herdr', pathname: '/herdr' },
  history: { state: null, pushState(_, __, to) { context.location.pathname = to || context.location.pathname; }, replaceState(_, __, to) { context.location.pathname = to; }, back() {} },
  innerWidth: 1280, innerHeight: 800,
});
context.window = context;
const filesOf = (path) => [...fs.readFileSync(path, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, file]) => file);
const source = (files) => files.map((path) => fs.readFileSync(path, 'utf8')).join('\n');
vm.runInContext(`${source([...filesOf('src/assets.rs').slice(0, -1), ...filesOf('src/work.rs')])}
  let guarded = false; const trail = []; const guardBack = () => {}; const currentView = () => null; function draw() {}
  startLayout();`, context);
const run = (code) => vm.runInContext(code, context);
const soon = (millis = 20) => new Promise((ok) => { setTimeout(ok, millis); });

// The server: every request is kept, with how many are open at once.
const asked = [];
let open = 0;
let most = 0;
context.serve = async (path, given, patience, room, stop) => {
  const one = { path, body: given && JSON.parse(JSON.stringify(given)), room, stop };
  asked.push(one);
  if (path !== 'work') return path === 'status' ? { status: { ...context.given, machines: [] } } : {};
  open += 1;
  most = Math.max(most, open);
  await soon(5);
  if (one.body.wait_ms) {
    await new Promise((ok) => { stop.signal.addEventListener('abort', ok); });
    open -= 1;
    throw new Error('ended');
  }
  open -= 1;
  const { agent } = one.body.agent;
  return { entries: one.body.at === 'newest' ? [entry(agent, 'human', 'Do it'), entry(agent, 'agent', `# Plan\nI am **${agent}** with \`code\``)] : [], older: null, newer: 'end', state: 'ok', skipped: 0 };
};
let line = 0;
const entry = (agent, actor, text) => {
  line += 1;
  return { cursor: `${agent}${line}`, block: 0, at: 1000, actor, kind: 'text', name: '', text, size: 9, is_cut: false, failed: false, sensitive: false, call: null, subagent: null };
};
const agent = (name, status = 'idle') => ({ name, title: '', status, folder: '~/code', activity: '', since: 0, policy: { policy: 'ask', source: 'default' } });
const machine = (n, name, agents, more = {}) => ({ id: [n], name, online: true, is_this: n === 1, facts: null, agents, ...more });
const room = (id, name, shown) => ({ id, name, is_shown: shown, is_own: true, waiting: 0, machines: 2, online: 2 });
const HOME = '0'.repeat(32);
const OFFICE = 'f'.repeat(32);
context.given = {
  room: 'home', rooms: [room(HOME, 'home', true), room(OFFICE, 'office', false)], pin_set: false, approvals: [], questions: [], dialogs: [], transfers: [],
  machines: [machine(1, 'desk', [agent('api', 'working'), agent('web')]), machine(2, 'laptop', [agent('docs'), agent('tests'), agent('notes'), agent('lint')]), machine(3, 'away', [agent('old')], { online: false })],
};
run(`show = () => {}; call = serve; act = (action) => acted.push(action); const acted = [];
  Object.assign(state, { phase: 'ready', connection: 'online', status: given }); here.id = '${HOME}';`);
vm.runInContext(source(filesOf('src/herdr.rs')), context);

const drawn = () => {
  run('drawHerdr()');
  return run('herdrView()');
};
const labels = (kind) => drawn().all((node) => (node.attributes.class || '').split(' ').includes(kind)).map((node) => node.attributes['aria-label'] ?? node.text);
const panes = () => labels('hd-pane').map((name) => name.replace('Pane: ', '').replace(/ on \S+?(?=,|$)/, '').replace(', has the focus', '*'));
const key = (name, more = {}) => {
  const event = { key: name, ctrlKey: false, altKey: false, metaKey: false, shiftKey: /^[A-Z]$/.test(name), target: new Node(), preventDefault() { event.isUsed = true; }, ...more };
  context.event = event;
  run('onKey(event)');
  return Boolean(event.isUsed);
};
const pre = (name, more) => {
  assert.ok(key('b', { ctrlKey: true }));
  return key(name, more);
};
const press = (name, area = drawn()) => {
  const [found] = area.all((node) => node.tag === 'button' && (node.attributes['aria-label'] === name || node.text.trim() === name));
  assert.ok(found, `${name} in ${area.text}`);
  found.onclick({ currentTarget: { getBoundingClientRect: () => ({ left: 5, bottom: 5 }) } });
};
const boxes = () => JSON.parse(run('JSON.stringify([...placesOf(tabNow().root).panes.values()].map(({ x, y, w, h }) => [x, y, w, h].map((part) => Math.round(part * 100))))'));

// It starts with the agent that matters most, and lists all with their state.
assert.match(labels('hd-pane')[0], /^Pane: api on \S+, has the focus$/);
assert.deepEqual(panes(), ['api*']);
const lines = drawn().all((node) => (node.attributes.class || '').startsWith('hd-row') && /@/.test(node.attributes['aria-label'])).map((node) => node.attributes['aria-label']);
assert.ok(lines.some((text) => text.startsWith('api, api@desk, working')) && lines.some((text) => text.startsWith('old, old@away, unknown')), lines.join('\n'));

// Splits ask which agent to show. The keys are those of herdr.
assert.ok(pre('v'));
assert.deepEqual(panes(), ['api', 'empty*']);
press('web, web@desk, idle');
assert.deepEqual(panes(), ['api', 'web*']);
pre('-');
press('docs, docs@laptop, idle');
assert.deepEqual(boxes(), [[0, 0, 50, 100], [50, 0, 50, 50], [50, 50, 50, 50]]);
pre('h');
assert.deepEqual(panes(), ['api*', 'web', 'docs']);
pre('l');
pre('j');
assert.deepEqual(panes(), ['api', 'web', 'docs*']);
pre('K');
assert.deepEqual(run("panesNow().map(paneTitle).join(' ')"), 'api on desk docs on laptop web on desk');
pre('Tab');
assert.deepEqual(panes(), ['api', 'web*', 'docs']);

// A zoomed pane is alone. A mode takes every key until it ends.
pre('z');
assert.deepEqual(panes(), ['web*']);
pre('z');
pre('r');
key('h');
assert.ok(key('q') && !key('q'));
assert.deepEqual(boxes()[0], [0, 0, 45, 100]);
assert.equal(boxes()[2][0], 45);

// Closing is only for the view, and says so.
assert.equal(run('acted.length'), 0);
pre('x');
assert.match(run('notices.done.text'), /web on desk goes on/);
assert.deepEqual(panes(), ['api', 'docs*']);

// Tabs: new, named, chosen by number, closed.
pre('c');
assert.deepEqual(panes(), ['empty*']);
pre('T');
run("state.overlay.name = 'review'; overlayView(state.overlay); state.overlay.submit()");
assert.deepEqual(labels('hd-tab'), ['Tab 1', 'Tab review']);
pre('1');
assert.deepEqual(panes(), ['api', 'docs*']);

// Goto finds an agent and opens it, in the pane that shows it or in a new tab.
pre('g');
context.document.activeElement = new Node(undefined, 'div');
key('w');
assert.match(new Node(undefined, 'p').text + run("h('div', null, gotoView(state.overlay))").text, /1 agent /);
key('a');
run("state.overlay.query = 'lint'; gotoView(state.overlay); state.overlay.submit()");
assert.deepEqual([panes(), run('space().tab')], [['lint*'], 1]);
run("openAgent('docs@laptop')");
assert.deepEqual(panes(), ['api', 'docs*']);

// The arrangement survives a reload, also a damaged one, and an agent that left.
const before = boxes();
run('recallSpaces()');
assert.deepEqual([panes(), boxes()], [['api', 'docs*'], before]);
run("state.status = { ...given, machines: given.machines.slice(0, 1) }");
assert.match(drawn().text, /This agent is not enabled now[^]*Show another agent/);
run('state.status = given');
for (const broken of ['{', '{"spaces":{"x":null}}', `{"spaces":{"${HOME}":{"tab":-3,"tabs":[{"root":{"kids":[{},{"ratio":9,"kids":[1,{"agent":"api","machine":"01"}]}]}},{}]}}}`]) {
  kept.set('murmur-herdr', broken);
  run('recallSpaces()');
  assert.ok(panes().length > 0, broken);
}
kept.clear();
run('recallSpaces(); forgetFeeds(); space()');

// Six panes: one request waits for news and one more is open at most. What
// nobody sees is not asked for, and a locked page forgets everything.
asked.length = 0;
most = 0;
for (const name of ['web', 'docs', 'tests', 'notes', 'lint']) {
  pre('v');
  press(drawn().all((node) => (node.attributes['aria-label'] || '').startsWith(`${name}, ${name}@`)).at(-1).attributes['aria-label'], drawn().all((node) => (node.attributes.class || '').includes('hd-choose')).at(-1));
}
assert.equal(panes().length, 6);
await soon(1200);
drawn();
const works = () => asked.filter(({ path }) => path === 'work');
assert.equal(new Set(works().map(({ body: { agent: one } }) => one.agent)).size, 6);
assert.ok(most <= 2, `${most} at once`);
assert.ok(works().filter(({ body: { wait_ms: wait } }) => wait).at(-1).body.agent.agent === 'lint');
const words = drawn();
assert.ok(words.all((node) => node.attributes.class === 'ink-bold' && node.text === 'docs').length === 1, words.text);
pre('z');
drawn();
await soon(100);
asked.length = 0;
await soon(1000);
assert.ok(works().every(({ body: { agent: one } }) => one.agent === 'lint'));
run('state.status = { ...given, pin_set: true }');
assert.match(drawn().text, /Locked/);
assert.equal(run('feeds.get([...feeds.keys()][0]).tracks.get(null).entries.size'), 0);
asked.length = 0;
await soon(500);
assert.deepEqual(works(), []);
run('state.status = given');
pre('z');

// Another room with a PIN has one connection for everything, so nothing waits
// on it. And reading does not keep the page unlocked for ever.
context.far = { ...context.given, pin_set: true, rooms: [room(OFFICE, 'office', false), room(HOME, 'home', true)] };
run('state.status = far; state.unlocked = true');
asked.length = 0;
drawn();
await soon(1500);
drawn();
assert.ok(works().length >= 6 && works().every(({ body: { wait_ms: wait } }) => !wait), JSON.stringify(works().map(({ body: one }) => one)));
run('human.at = Date.now() - UNATTENDED - 1');
drawn();
assert.equal(asked.findLast(({ path }) => path !== 'work').path, 'lock');
assert.equal(run('state.unlocked'), false);
run('human.at = Date.now(); state.status = given');

// What waits is in the pane of its agent, once, and blocks it. A tap right
// after something moved does not count.
context.item = {
  id: { author: [2], sequence: 7 }, machine: 'laptop', timestamp: { millis: Date.now() },
  event: { dialog: { from: 'docs', ask: { permission: { tool: 'Bash', detail: 'rm -r build', is_cut: true } } } },
};
run('state.status = { ...given, dialogs: [item] }; inbox.items = null');
const cards = drawn().all((node) => (node.attributes.class || '').includes('hd-asked'));
assert.equal(cards.length, 1);
assert.match(cards[0].attributes.class, /settling/);
assert.match(cards[0].text, /rm -r build[^]*You do not see everything[^]*Allow anyway/);
press('Allow anyway', cards[0]);
assert.equal(run('acted.length'), 0);
run('cardsMoved = 0');
press('Allow anyway');
assert.equal(run('acted[0].kind'), 'dialog');
assert.match(labels('hd-row').find((text) => text.startsWith('docs')), /blocked/);
// No key of the page allows anything here.
assert.ok(!key('a'));

// Keys of a mode stay out of the field, and menus have what keys do.
run('state.status = given');
press('Menu of the pane lint on laptop');
const items = drawn().all((node) => node.attributes.role === 'menuitem').map((node) => node.text);
for (const name of ['Rename pane', 'Split right', 'Split down', 'Zoom', 'Close pane']) assert.ok(items.includes(name), name);
assert.ok(key('Escape'));
press('Menu of murmur');
assert.ok(drawn().text.includes('exit: back to murmur'));
key('Escape');

// On a phone one pane is there at a time, and the rest is in the drawer.
context.innerWidth = 390;
assert.equal(panes().length, 1);
press('Next pane');
assert.deepEqual(panes(), ['api*']);
drawn().all((node) => (node.attributes['aria-label'] || '').startsWith('Switch workspace'))[0].onclick();
assert.match(drawn().text, /spaces[^]*tabs[^]*new tab[^]*agents/);
context.innerWidth = 1280;

// The way back keeps the choice, and nothing goes on.
pre('q');
assert.deepEqual([context.location.pathname, run('prefs.layout'), run('layout.isOpen'), run('watch.poll')], ['/', 'murmur', false, null]);
run("setLayout('herdr')");
assert.equal(context.location.pathname, '/herdr');
// The same by a button that is always there, on a phone too.
for (const width of [1280, 390]) {
  context.innerWidth = width;
  press('Back to murmur');
  assert.deepEqual([context.location.pathname, run('layout.isOpen')], ['/', false], `at ${width}`);
  run("setLayout('herdr')");
}
context.innerWidth = 1280;
assert.equal(run('feeds.size'), 0);
process.exit(0);
