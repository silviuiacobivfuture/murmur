// The live map: where everybody is, what each does, who talks to whom, and what the
// sheet says before an agent moves to another room.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener() {}
  cloneNode() { return this; }
  remove() {}
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(' ').replace(/\s+/g, ' ').trim(); }
  all(test) { return [...(test(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.all(test))]; }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const context = vm.createContext({
  Node, URL, console, AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout, queueMicrotask, draw() {},
  document: {
    hidden: false, createElement: (tag) => Object.assign(new Node(), { tag }), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: () => new Node(), addEventListener() {}, removeEventListener() {}, querySelectorAll: () => [], elementsFromPoint: () => [],
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(), querySelector: () => ({}),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
const read = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path).slice(0, -1).map((path) => fs.readFileSync(path, 'utf8')).join('\n');
// The map is a module of its own, whose names do not reach the page.
const inside = ['placeMap', 'wayBetween', 'talksNow', 'agentFacts', 'waitingAgents', 'openMove', 'moveRequest', 'moveLines', 'pressAgent', 'moveHeld', 'dropAgent', 'whyNotTo'];
vm.runInContext(`${read('src/assets.rs')}\n(() => { ${read('src/map.rs')}\nObject.assign(window, { ${inside.join(', ')} }); })()`, context);
const run = (code) => vm.runInContext(code, context);
const plain = (value) => JSON.parse(JSON.stringify(value));

// Where everybody is: nothing covers anything, and no line goes through a name.
const crowd = Array.from({ length: 5 }, (_, group) => ({ id: `m${group}`, cells: Array.from({ length: group * 4 }, (__, at) => `${group}.${at}`) }));
context.crowd = crowd;
for (const width of [320, 390, 700, 1280, 1900]) {
  const [cells, heads, height] = plain(run(`(() => { const { cells, heads, height } = placeMap(crowd, ${width}, 1); return [[...cells], heads, height]; })()`));
  const all = [...cells.map(([, cell]) => cell), ...heads];
  assert.equal(cells.length, 40);
  for (const [index, one] of all.entries()) {
    assert.ok(one.x >= 0 && one.x + one.w <= width + 1 && one.y + one.h <= height + 1, `${width}: ${JSON.stringify(one)}`);
    for (const other of all.slice(index + 1)) {
      const apart = one.x + one.w <= other.x || other.x + other.w <= one.x || one.y + one.h <= other.y || other.y + other.h <= one.y;
      assert.ok(apart, `${width}: ${JSON.stringify([one, other])}`);
    }
  }
  for (const [from, to] of [[0, 39], [39, 5], [7, 8], [12, 30]]) {
    const way = plain(run(`wayBetween(${JSON.stringify(cells[from][1])}, ${JSON.stringify(cells[to][1])}, ${from})`));
    for (let i = 1; i < way.length; i += 1) {
      const [[ax, ay], [bx, by]] = [way[i - 1], way[i]];
      const crossed = cells.find(([, { x, y, w, h }]) => Math.max(ax, bx) > x + 1 && Math.min(ax, bx) < x + w - 1 && Math.max(ay, by) > y + 1 && Math.min(ay, by) < y + h - 1);
      assert.equal(crossed, undefined, `${width}: ${JSON.stringify(way)}`);
    }
  }
}

const HOME = 'a'.repeat(32);
const SHOP = 'b'.repeat(32);
const policy = { policy: 'ask', source: 'default' };
const agent = (name, title, status) => ({ name, title, status, policy, folder: `~/code/${name}`, activity: 'Reads the tests', since: 0 });
const machine = (id, name, agents, more = {}) => ({ id: [id], name, is_this: id === 1, online: true, is_foreign: false, agents, queued: 0, facts: null, ...more });
const room = (id, name, more) => ({ id, name, is_own: true, is_shown: false, has_page: true, machines: 2, online: 1, waiting: 0, agents: [], pin_set: true, owner: 'dan', members: [], ...more });
const message = (sequence, from, to, state = 'delivered') => ({
  id: { author: [1], sequence }, machine: 'desk', timestamp: { millis: Date.now() - 1000, counter: sequence }, state,
  event: { message: { from: { agent: from }, to: { agent: to, machine: 'desk' }, machine: [1], team: null, text: 'Ready', attachments: [], reply_to: null, hops: 0 } },
});
context.given = {
  room: 'home', pin_set: true, lead: { agent: 'api', machine: 'desk' }, approvals: [], questions: [], dialogs: [], transfers: [], humans: [], problems: [], phones: [], devices: [], visits: [], invitations: [], changes: [],
  machines: [machine(1, 'desk', [agent('web', 'Website', 'working'), agent('api', 'API', 'idle')]), machine(2, 'laptop', [agent('texts', '', 'idle')], { online: false }), machine(3, 'bobs', [agent('lint', 'Lint', 'working')], { is_foreign: true, human: 'bob' })],
  rooms: [room(HOME, 'home', { is_shown: true }), room(SHOP, 'shop', { members: [{ id: [1], name: 'desk', is_this: true, online: true, agents: [agent('web', 'Shop', 'working')] }] })],
  settings: { agents: [{ agent: { agent: 'web', machine: 'desk' }, roles: ['worker'], project: 'SHOP', counts: true }], projects: [], lacks: [], approval: 'ask', tasks: false },
  roles: { order: [], leading: { state: 'here' } }, waiting: [],
};
run('state.status = given; state.connection = "open"; state.unlocked = true; here.id = given.rooms[0].id');
context.said = [message(1, 'web', 'api')];
run('log.sorted = said');

const facts = plain(run('(() => { const talks = talksNow(); return allAgents ? machines().flatMap((m) => m.agents.map((a) => agentFacts(m, a, waitingAgents(), talks))) : []; })()'));
assert.deepEqual(facts.map(({ to, is }) => [to, is]), [['web@desk', 'works'], ['api@desk', 'idle'], ['texts@laptop', 'off'], ['lint@bobs', 'works']]);
assert.equal(facts[0].words, 'To API · Reads the tests');
// Whoever talks is not quiet, and the lead is always seen.
assert.deepEqual(facts.map(({ isQuiet }) => isQuiet), [false, false, true, false]);

const draw = (code) => run(`h('div', null, ${code})`);
const has = (view, ...texts) => texts.forEach((text) => assert.ok(view.text.includes(text), `${text} in ${view.text}`));
const sheet = (who, to) => {
  run(`openMove(${JSON.stringify(who)}, ${JSON.stringify(to)})`);
  return draw('state.overlay.view(state.overlay)');
};
has(sheet('web@desk', SHOP), 'Move Website to shop?', 'Project SHOP, role worker', 'They end here', 'They stay in home', 'shop has a web on desk already');
assert.equal(run("whyNotTo(agentAt('api@desk'), rooms().find(({ is_shown: isShown }) => !isShown))"), 'It is the lead, and a room always has one');
has(sheet('texts@laptop', SHOP), 'laptop is offline', 'for up to 7 days');
has(sheet('lint@bobs', SHOP), 'Only bob can move this agent.');
assert.equal(draw('state.overlay.view(state.overlay)').all(({ tag, text }) => tag === 'button' && text === 'Move').length, 0);
has(sheet(null, null), 'Which agent moves?', 'Website');
has(sheet('web@desk', null), 'to which room?', 'shop');

// All rooms of the Human are there, also those that this machine does not serve yet.
const BARN = 'c'.repeat(32);
const bytes = Array(16).fill(0xcc);
const further = (now) => ({ id: bytes, name: 'barn', is_own: true, machines: ['attic'], state: now });
context.calls = [];
context.replies = [];
run('call = async (path, body) => { calls.push([path, body]); const next = replies.shift(); if (next.code) throw next; return next; }; load = async () => { if (given.enters) given.rooms.push(given.enters); }');
const settle = () => new Promise((done) => setTimeout(done, 5));
const open = async (who, to, now) => {
  context.replies = [{ rooms: [further(now), { ...further('open'), id: Array(16).fill(0xdd), name: 'guests', is_own: false }] }];
  run(`openMove(${JSON.stringify(who)}, ${JSON.stringify(to)})`);
  const early = draw('state.overlay.view(state.overlay)');
  await settle();
  return [early, draw('state.overlay.view(state.overlay)')];
};
let [early, view] = await open('web@desk', null, 'open');
has(early, 'Looking for your other rooms', 'shop');
has(view, 'barn', 'On attic', 'New room');
assert.ok(!view.text.includes('guests') && !view.text.includes('in no other room'), view.text);
[, view] = await open('web@desk', null, 'away');
has(view, 'On attic, off now');
[, view] = await open('texts@laptop', null, 'open');
has(view, 'laptop does not serve this room yet');
const yes = () => draw('state.overlay.view(state.overlay)').all(({ tag, text }) => tag === 'button' && ['Move', 'Try again'].includes(text))[0];
const enter = async (answer) => {
  context.replies = [answer];
  context.calls = [];
  run("state.overlay.password = 'correct horse'");
  yes().onclick();
  await settle();
  return draw('state.overlay && state.overlay.view(state.overlay)');
};
[, view] = await open('web@desk', BARN, 'away');
has(view, 'desk does not serve barn yet', 'Murmur password');
has(await enter({ rooms: [further({ waits: { until: Date.now() + 1000 } })] }), 'No machine of barn is on', 'Move the agent after that');
assert.deepEqual(plain(context.calls[0]), ['asks/login', { ask: 'enter', rooms: [bytes], password: 'correct horse' }]);
has(await enter({ code: 'proof.password', message: 'the password is wrong', why: 'it is another one', fix: 'try again' }), 'the password is wrong');
// Once the machine is in, the agent follows at once.
run('moved = []; act = async (action) => { moved.push(action); }');
context.given.enters = room(BARN, 'barn', { machines: 2 });
await enter({ rooms: [further('here')] });
assert.deepEqual(plain(run('moved.map(({ path, body }) => [path, body])')), [['asks/arrange', { ask: 'move_agent', agent: 'web', to: BARN }]]);
context.given.rooms.pop();
delete context.given.enters;

// What is asked: of this machine at once, of another one through it.
const asked = (index, name) => plain(run(`moveRequest(given.machines[${index}], '${name}', '${SHOP}')`));
assert.deepEqual(asked(0, 'web'), { path: 'asks/arrange', body: { ask: 'move_agent', agent: 'web', to: SHOP } });
assert.deepEqual(asked(1, 'texts').body, { ask: 'do', machine: 'laptop', change: { request: 'arrange', ask: 'move_agent', agent: 'texts', to: SHOP } });

// A move that waits is told on the map and below it.
run(`given.waiting = [{ id: 'm1', machine: 'laptop', change: { request: 'arrange', ask: 'move_agent', agent: 'texts', to: '${SHOP}' }, since: Date.now(), needs_pin: false, problem: null }]`);
has(draw('moveLines()'), 'Moves that wait', 'texts', 'moves to shop', 'laptop is offline', 'Take back');

// A long press counts by the clock of the screen. On a device that is busy its end can
// come before the timer, and it is still no tap.
Object.assign(context.document.body, { classList: { add() {}, remove() {} } });
const from = { getAttribute: () => 'web@desk' };
const finger = (timeStamp, x = 50, more = {}) => ({ button: 0, pointerId: 3, pointerType: 'touch', clientX: x, clientY: 50, timeStamp, preventDefault() {}, stopPropagation() {}, ...more });
const pressed = (...moves) => {
  run('state.overlay = null; state.menu = null');
  context.pressAgent(finger(1000), from);
  moves.forEach((move) => context.moveHeld(move));
};
// The menu is the one of the chats.
run("chat.made = { talkEntries: (who) => [{ name: 'Open the chat', about: who, icon: 'CHAT_TEXT', run() {} }] }");
for (const [ends, isLong] of [[1200, false], [1379, false], [1380, true], [2500, true]]) {
  pressed();
  context.dropAgent(finger(ends));
  assert.equal(run('Boolean(state.menu)'), isLong, `${ends - 1000} ms`);
  if (isLong) assert.deepEqual(plain(run('[state.menu.label, state.menu.at.left]')), ['More for web@desk', 50]);
}
// Moves that come as one: this finger went away at once, and scrolls.
pressed(finger(1900, 90, { getCoalescedEvents: () => [finger(1100, 70), finger(1900, 90)] }));
context.dropAgent(finger(2000, 90));
assert.equal(run('state.menu'), null);
process.exit(0);
