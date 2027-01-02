// The three steps to the first answer, and what can be added later: every word of them
// comes from the server, and each button leads to what is there for it anyway. `guide.rs` keeps `guide.json` true.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) {
    Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } });
  }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join(' '); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const GUIDES = JSON.parse(fs.readFileSync('tests/guide.json', 'utf8'));
const HOME = 'a'.repeat(32);
const agent = (name) => ({ name, title: '', status: 'idle', folder: `/${name}`, activity: '', since: 1, policy: { policy: 'ask', source: 'default' } });
const status = {
  version: '0.6.0', room: 'home', pin_set: false, transfers: [], phones: [], questions: [], approvals: [], changes: [], removed_talks: [], humans: [], invitations: [], popups: 'simple', lead: null, web: 'https://desk.example',
  machines: [{ id: [1], name: 'desk', online: true, is_this: true, facts: null, round_trip_micros: null, queued: 0, agents: [] }],
  rooms: [{ id: HOME, name: 'home', owner: null, is_own: true, is_shown: true, has_page: true, machines: 1, online: 1, waiting: 0, agents: [], pin_set: false }],
  settings: { purpose: null, done: null, rules: null, language: null, approval: null, tasks: false, projects: [], agents: [], lacks: ['lead', 'worker'] },
};
let guide = GUIDES.empty;
let isHere = false;
const asked = [];
const answers = {
  status: () => [200, { now: Date.now(), phone: 'phone', unlocked: true, here: isHere, problems: [], status, guide }],
  history: () => [200, []], inbox: () => [200, { items: [], more: false }],
  'asks/defaults': () => [200, { reply: 'defaults', password: false, pin: false }], 'asks/route': () => [200, { reply: 'router', always_ask: false }],
  'asks/change': () => [200, { flows: [], members: [], loosens: false, notes: [], guarded: false, seen: 's' }],
};
const later = () => new Promise((ok) => { setTimeout(ok, 2); });
const fetch = async (path, { body }) => {
  const [, room, name] = /^\/api\/(?:([0-9a-f]{32})\/)?([\w/]+)/.exec(path);
  const sent = body && JSON.parse(body);
  if (body) asked.push([name, sent, room]);
  await later();
  const [code, reply] = (answers[name] || (() => [204]))(sent);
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
// From here on, only what is on every screen is there.
context.document.getElementById = (name) => (['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
for (const file of ['inbox', 'more', 'inside', 'machines', 'agents', 'own', 'sheets', 'chat', 'extra', 'settings', 'share']) run(`(() => { ${listed(`src/${file}.rs`)} })()`);
const settled = () => new Promise((ok) => { setTimeout(ok, 40); });
const drawn = async () => {
  run("h('div', null, currentView())");
  await settled();
  return run("h('div', null, currentView())");
};
const at = async (name, view = 'Home') => {
  guide = typeof name === 'string' ? GUIDES[name] : name;
  // Whom the choices of a lead and a worker offer.
  const own = status.machines[0] || {};
  own.agents = ['agents', 'talk', 'works'].includes(name) ? [agent('api'), agent('web')] : [];
  status.settings.agents = own.agents.map((one) => ({ agent: { agent: one.name, machine: 'desk' }, roles: [], project: null, counts: true }));
  context.given = answers.status()[1];
  run(`applyStatus(given); state.phase = 'ready'; state.connection = 'online'; state.overlay = null; state.view = '${view}'`);
  return drawn();
};
const named = (node, name) => node.find(({ attributes, kids }) => attributes['aria-label'] === name || (attributes.type === 'button' && kids.some((kid) => kid.text.trim() === name)));
const press = async (node, name) => {
  const [found] = named(node, name);
  assert.ok(found, `${name} in ${node.text}`);
  assert.equal(found.attributes['aria-disabled'], undefined, name);
  await (found.onclick || found.attributes.onclick)({ stopPropagation() {}, preventDefault() {} });
  await settled();
};
const guided = () => asked.filter(([name]) => name === 'asks/arrange').map(([, sent]) => sent);

// In no room, there are the same three steps as in the terminal and the window.
const inRoom = { room: status.room, rooms: status.rooms, machines: status.machines };
// Such a machine has its page only on itself.
isHere = true;
Object.assign(status, { room: null, rooms: [], machines: [] });
// Code in a text is a part of its own on the page.
const flat = (one) => one.replaceAll('`', '').replace(/\s+/g, ' ');
for (const name of ['first', 'another', 'no net']) {
  const shown = (await at(name)).text;
  assert.equal(GUIDES[name].steps.length, 3);
  for (const { title, mark, why, state, lines, action, other } of GUIDES[name].steps) {
    const now = mark === 'now' ? [why, state, action, other, ...lines.flatMap((line) => [line.text, line.copy])] : [];
    for (const text of [title, ...now]) if (text) assert.ok(flat(shown).includes(flat(text)), `${name}: ${text} in ${shown}`);
  }
  assert.ok(shown.includes('Accept an invitation'));
}
await press(await at('another'), 'Log in there');
assert.equal(run('state.overlay.what'), 'find');
await press(await at('first'), 'Create a room');
assert.equal(run('state.overlay && state.overlay.kind'), 'room');
// One that does not know the steps still offers a room.
assert.ok((await at(null)).text.includes('Create a room'));
Object.assign(status, inRoom);
isHere = false;

// The Inbox has the list, and only what is next has its controls.
let node = await at('empty');
assert.ok(node.text.includes('Set up your room') && node.text.includes('2 of 3 done'), node.text);
for (const gone of ['Nothing waits for you', 'is not ready', 'No agent has joined yet']) assert.ok(!node.text.includes(gone), gone);
const [next] = GUIDES.empty.steps.filter(({ mark }) => mark === 'now');
assert.equal(next.step, 'talk');
for (const line of next.lines) assert.ok(node.text.includes(line.text) && (!line.copy || node.text.includes(line.copy)), line.text);
assert.ok(!node.text.includes(GUIDES.empty.steps.find(({ step }) => step === 'roles').why));
await press(node, 'Hide');
assert.deepEqual(guided().pop(), { ask: 'set_guide', hidden: true, skipped: [] });

// What was skipped before stays skipped.
const { title: machinesTitle } = GUIDES.empty.steps.find(({ step }) => step === 'machines');
await press(await at('empty', 'Guide'), `Skip: ${machinesTitle}`);
assert.deepEqual(guided().pop(), { ask: 'set_guide', hidden: false, skipped: ['machines'] });

// Every word of every step is in the whole list.
for (const [name, { steps }] of Object.entries(GUIDES)) {
  if (steps.length === 3) continue;
  node = await at(name, 'Guide');
  for (const { title, why, state, lines, mark, action } of steps) {
    for (const text of [title, state, mark !== 'done' && why, action, ...lines.flatMap((line) => [line.text, line.copy])]) if (text) assert.ok(flat(node.text).includes(flat(text)), `${name}: ${text}`);
  }
}

// The buttons.
await press(await at('machines'), 'Add a Claude that is open');
assert.equal(run('state.overlay && state.overlay.kind'), 'members');
await press(await at('machines'), 'New agent');
assert.equal(run('state.overlay && state.overlay.kind'), 'new-agent');
await press(await at('empty', 'Guide'), 'Set a PIN');
assert.equal(run('state.overlay.purpose'), 'set');
await press(await at('machines', 'Guide'), 'Use Auto');
assert.deepEqual(asked.filter(([name]) => name === 'asks/change')[0][1], { ask: 'preview', change: { change: 'approval', of: 'room', policy: 'auto' } });
await press(await at('empty', 'Guide'), 'Connect Plane');
assert.equal(run('state.view'), 'Plane');

// A room that works says it in one line at most, and an older murmur says nothing.
node = await at('works');
assert.ok(!node.text.includes('Set up your room') && node.text.includes(GUIDES.works.quiet), node.text);
node = await at(null);
assert.ok(node.text.includes('Nothing waits for you') && !node.text.includes('Set up your room'));

// Hidden, it is in the settings.
node = await at({ ...GUIDES.empty, hidden: true, on_home: false }, 'Settings');
await press(node, 'Open the list');
assert.equal(run('state.view'), 'Guide');
await press(await drawn(), 'Show this list in the Inbox');
assert.equal(guided().pop().hidden, false);
console.log('the list of what a room needs is shown, skipped, hidden and found again');
process.exit(0);
