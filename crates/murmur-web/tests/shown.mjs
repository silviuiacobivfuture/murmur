// All that the Human has to see is there. The list belongs to the window, whose
// test reads it as well, so that neither shows less than the other.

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
  // A command in a sentence is part of it.
  get words() { return this.data ?? this.kids.map((kid) => kid.words).join(''); }
  get text() { return this.data ?? (this.attributes.class === 'note' ? this.words : [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join('\n')); }
}
const SHOP = { id: 'p1', key: 'SHOP', name: 'Shop', review: 'r', open: 2 };
const WEB = { id: 'p2', key: 'WEB', name: 'Website', review: null, open: 1 };
const names = ['api', 'web', 'texts', 'tests'];
const at = (index) => ({ agent: names[index], machine: index === 2 ? 'laptop' : 'desk' });
const task = (key, title, state, more) => ({ key, title, project: key.split('-')[0], state, marks: [], worker: null, reviewer: null, since: 5, sent: true, seen: '', ...more });
const tasks = [
  task('SHOP-9', 'Customers can pay with their card', 'review', { worker: at(0), reviewer: at(1), marks: [{ mark: 'needs_finish' }] }),
  task('SHOP-4', 'The shop has its price list', 'in_work', { worker: at(2), marks: [{ mark: 'waits', what: 'the texts for the price list' }] }), task('WEB-1', 'The website has a map', 'to_do'),
];
const agent = (name) => ({ name, title: '', status: 'idle', activity: 'Reads', folder: `~/code/${name}`, since: 1, policy: { policy: 'ask', source: 'default' } });
const machine = (id, name, agents, more = {}) => ({ id: [id], name, is_this: id === 1, online: true, facts: null, round_trip_micros: null, queued: 0, agents: agents.map(agent), ...more });
const change = { id: { author: [1], sequence: 7 }, by: { agent: 'api' }, machine: 'desk', at: 5, why: 'We ask often.', change: { change: 'approval', of: 'room', policy: 'auto' }, outcome: { flows: [], members: [], loosens: true, notes: [], guarded: true, seen: 's' }, blocked: null };
const text = (written, before = null) => ({ text: written, by: 'human', machine: 'desk', at: 5, before });
const ROOM = 'a'.repeat(32);
const plane = { address: 'https://plane.example.com', workspace: 'shop', account: { id: 'u', name: 'murmur' }, you: null, asker: 'desk', keepers: ['desk'], at: 5, unsent: 0, problem: null };
const status = {
  version: '0.5.0', room: 'home', pin_set: true, lead: null, transfers: [], phones: [], questions: [], approvals: [], dialogs: [], changes: [change], removed_talks: [], humans: [], invitations: [], visits: [], popups: 'simple', plane, tasks,
  machines: [machine(1, 'desk', ['api', 'web', 'tests']), machine(2, 'laptop', ['texts'], { online: false, queued: 2 })],
  rooms: [{ id: ROOM, name: 'home', is_own: true, is_shown: true, has_page: true, machines: 2, online: 1, waiting: 0, agents: [], pin_set: true }],
  roles: { order: [], leading: { state: 'here' } },
  login: { has_password: true, logged_in: true, is_behind: true, others: ['tablet'], forgotten: [{ machine: 'laptop', counts_at: 1900000000000 }], guessed: { machine: 'laptop', from: '192.0.2.7', at: 1899913600000 }, machines: [{ name: 'desk', is_this: true, online: true }, { name: 'laptop', is_this: false, online: true }] },
  settings: {
    purpose: text('Sell coffee'), done: text('It works', 'It runs'), rules: text(''), language: 'en', approval: 'ask', tasks: true, finisher: 'reviewer', lead_begins: false, projects: [SHOP, WEB], lacks: ['lead'],
    agents: names.map((_, index) => ({ agent: at(index), roles: [index === 1 ? 'reviewer' : 'worker'], project: index < 3 ? 'SHOP' : 'WEB', counts: index !== 1 })),
  },
};
const message = { id: { author: [1], sequence: 11 }, machine: 'desk', timestamp: { millis: 5, counter: 0 }, state: 'awaiting_approval', event: { message: { from: { agent: 'api' }, to: { agent: 'web', machine: 'desk' }, machine: [1], group: null, text: 'Ready', attachments: [], reply_to: null, hops: 0 } } };
const items = [{ kind: 'approval', item: message }, { kind: 'change', change }, { kind: 'task', task: tasks[0], wish: 'finish' }].map((what) => ({ room: ROOM, room_name: 'home', what }));
const answers = {
  status: () => ({ now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status }), history: () => [], inbox: () => ({ items, more: false }),
  'asks/defaults': () => ({ reply: 'defaults', password: true, pin: false }), 'asks/route': () => ({ reply: 'router', always_ask: false }), 'asks/room': () => ({ templates: [{ template: { name: 'build', about: 'Makes things' }, built_in: true }] }),
  'asks/control': () => ({
    result: 'settings', control: 'no', starts: 'no', ssh: 'no', popups: 'simple', fast_sending: false, update_check: true, always_ask: false, rooms: [], phones: [], nets: null, page: null,
    storage: { limits: {}, received: 0, files: { space: 1, automatic: 1 } },
    local: {
      cursor: 'files', terminal: null, at_login: null, keys: { desktop: 'i3', installed: true, loaded: true, keys: [], problem: null },
      screen: { settings: { style: 'system', progress: true, boxes: { spot: 'top_right', monitor: 'pointer', edge: 24 }, files: { spot: 'bottom_right', monitor: 'pointer', edge: 24 } } },
    },
  }),
  'asks/sounds': () => ({
    reply: 'sounds', sounds: 'state', settings: { on: true, chosen: {}, quiet: null, not_in_front: false, paused_until: 0 }, chosen: null, silence: null, plays: { machine: 'desk', why: 'used' },
    machines: [{ name: 'desk', is_this: true, online: true, volume: 60 }, { name: 'laptop', online: true, volume: 60, problem: { message: 'The speakers are muted' } }],
  }),
  'asks/plane': () => ({ projects: [SHOP, WEB].map((one) => ({ ...one, writes: true })) }), 'asks/task': () => ({ reply: 'task', ...tasks[0], text: '', written_by: null, url: null, result: null, rounds: 1, steps: [] }),
};
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const context = vm.createContext({
  Node, URL, console, AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout,
  fetch: async (path) => ({ status: 200, ok: true, headers: { get: () => null }, text: async () => JSON.stringify((answers[path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '').split('?')[0]] || (() => null))()) }),
  document: {
    hidden: false, hasFocus: () => false, activeElement: { nodeName: 'BODY' }, addEventListener() {}, querySelector: () => ({}), createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280, innerHeight: 800,
});
context.window = context;
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n');
const run = (code) => vm.runInContext(code, context);
run(listed('src/assets.rs'));
context.document.getElementById = (name) => (['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
// The map waits for its style, which nobody loads here.
const WAITS = /^await [^]*?^\}\);$/m;
for (const file of ['inbox', 'more', 'inside', 'machines', 'chat', 'extra', 'plane', 'flow', 'seek', 'agents', 'work', 'map', 'own', 'sounds', 'settings', 'viewer', 'share', 'drive']) run(`(() => { ${listed(`src/${file}.rs`).replace(WAITS, '')} })()`);
context.given = answers.status();
context.given.status.pin_set = false;
for (const room of context.given.status.rooms) Object.assign(room, { is_ready: false, pin_set: false, brief: { lead: { agent: 'api', machine: 'desk' }, approval: null, tasks: false, net: null } });
run('applyStatus(given); state.phase = "ready"; state.connection = "online"; inbox.items = []');
const settled = () => new Promise((ok) => { setTimeout(ok, 60); });
await settled();
await run('loadInbox()');

const SCREENS = {
  home: "openView('Home')", rooms: "openView('Rooms')", room: 'openRoom()', agent: "openAbout('api@desk')", tasks: "openView('Tasks')", task: "openTask('SHOP-9')", machines: "openView('Machines')", machine: "openMachine('laptop')", settings: "openView('Settings')",
};
run("for (const id of ['people', 'machines', 'about', 'leads', 'nets', 'storage', 'name', 'what']) openedParts.add(`room ${id}`)");
const draw = () => run("h('div', null, currentView())").text;
const shown = {};
for (const [screen, open] of Object.entries(SCREENS)) {
  run(open);
  draw();
  await settled();
  shown[screen] = draw();
}

// The settings show one tab at a time, so one part of each is opened.
for (const part of ['guide', 'popups', 'boxes', 'place', 'progress', 'hotkeys', 'password', 'router', 'plane', 'sending']) {
  run(`openSettings('${part}')`);
  draw();
  await settled();
  shown.settings += draw();
}

// A conversation with everything that a message can be.
const said = (n, text, state, more = {}) => ({
  id: { author: [1], sequence: n }, machine: 'desk', timestamp: { millis: Date.now() - (10 - n) * 1000, counter: 0 }, state, reason: null, taken_back: false,
  event: { message: { from: 'user', to: { agent: 'api', machine: 'desk' }, machine: [1], group: null, text, attachments: [], reply_to: null, hops: 0 } }, ...more,
});
const aside = (n, state) => {
  const { event, ...more } = said(n, 'Look there', state);
  return { ...more, event: { to_subagent: { message: event.message, subagent: JSON.stringify({ id: 'x', kind: 'Explore', task: 'Find it' }) } } };
};
const reply = said(2, '# Error codes\n```\nlet a = 1;\n```', null, {});
reply.event = { answer: { from: 'api', text: reply.event.message.text, to: { author: [1], sequence: 1 }, group: null } };
context.said = [said(1, 'Done?', 'delivered'), reply, said(3, 'Wait', 'received'), said(4, 'Late', 'expired'), said(5, 'Gone', 'expired', { taken_back: true }), aside(6, 'ready'), aside(7, 'expired')];
// One that another agent wrote to this one.
const asks = said(8, 'Which port is it?', 'delivered');
asks.event.message.from = { agent: 'web' };
context.said.push(asks);
context.said[0].event.message.attachments = ['login page.png', 'answers of the server.log'].map((name, index) => ({
  name, size: 21_000, hash: Array(32).fill(index + 1), media_type: index ? 'text/plain' : 'image/png',
}));
const api = context.given.status.machines[0].agents[0];
Object.assign(api, { status: 'working', activity: 'Bash: cargo test routes' });
const talk = () => run("applyStatus(given); forgetHistory(); absorb(null, said.toReversed(), 200); sortThreads(); openConversation('api@desk'); state.view = 'Messages'; h('div', null, currentView())").text;
talk();
shown.talk = talk();
api.status = 'idle';
context.given.status.machines[0].facts = { version: '0.6.0', restartable: [], subagents: {}, turns: { api: { end: { error: { kind: 'rate_limit' } }, at: Date.now() - 60000 } } };
shown.stopped = talk();

// Those of the page alone.
for (const [screen, ...texts] of [
  ['room', 'Overview', 'What it is for', 'Agents: api on desk, web on desk, texts on laptop'], ['home', 'Inbox', 'From murmur', 'It needs a lead, which murmur chooses.', '2 messages wait for it'], ['agent', 'Project of api@desk: SHOP', 'Set for the room.'],
]) for (const one of texts) assert.ok(shown[screen].includes(one), `${screen} | ${one} in ${shown[screen]}`);

const LIST = process.env.SHOWN || '../murmur-window/tests/shown.txt';
if (fs.existsSync(LIST)) {
  const lines = fs.readFileSync(LIST, 'utf8').split('\n').filter((line) => line.trim() && !line.startsWith('#')).map((line) => line.split(' | '));
  assert.ok(lines.length > 40, `${lines.length} lines`);
  assert.deepEqual(lines.filter(([screen, one]) => !(shown[screen] || '').includes(one)).map((line) => line.join(' | ')), []);
  console.log(`${lines.length} texts of the shared list are shown`);
} else console.log('The shared list is not there yet, so only the texts of the page were looked for');
process.exit(0);
