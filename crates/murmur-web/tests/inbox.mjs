// The Inbox: its groups and choices, one card at a time on a phone, the keys at a
// question of Claude, and what stays after an answer. The server is not there.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const made = new Map();
class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) {
    // A browser throws here too, and then shows what was there before.
    assert.ok(!name.startsWith('on'), `browsers block ${name} as an attribute`);
    this.attributes[name] = value;
    if (name === 'id') made.set(value, this);
  }
  getAttribute(name) { return this.attributes[name] ?? null; }
  hasAttribute(name) { return name in this.attributes; }
  getBoundingClientRect() { return { top: 100, bottom: 300 }; }
  closest(what) { return what === '.scroll' ? { getBoundingClientRect: () => ({ top: 0, bottom: 800 }) } : what === '.home-cards' ? this : null; }
  querySelector() { return null; }
  addEventListener() {}
  contains() { return false; }
  cloneNode() { return this; }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(' ').replace(/\s+/g, ' ').trim(); }
  all(test) { return [...(test(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.all(test))]; }
}
const heard = {};
const document = {
  activeElement: new Node(), body: new Node(), querySelector: () => null, getElementById: (id) => made.get(id) || (id.includes(' ') ? null : new Node()),
  createElement: (tag) => Object.assign(new Node(), { tag }), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
  addEventListener: (name, act) => { (heard[name] ||= []).push(act); }, documentElement: { dataset: {}, style: { setProperty() {} } },
};
const context = vm.createContext({
  Node, URL, console, setInterval() {}, setTimeout() {}, clearTimeout() {}, document,
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {},
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', href: 'https://desk.example/' }, innerWidth: 1280,
});
context.window = context;
context.trail = [];
const filesOf = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const files = [...filesOf('src/assets.rs').slice(0, -1), ...filesOf('src/inbox.rs')];
vm.runInContext(files.map((path) => fs.readFileSync(path, 'utf8')).join('\n'), context);
const run = (code) => vm.runInContext(code, context);
const plain = (value) => JSON.parse(JSON.stringify(value));
context.acted = [];
run('act = (action) => { acted.push(action); }; draw = () => {}; say = () => {}; loadScript = () => {}');

const HOME = 'a'.repeat(32);
const OFFICE = 'b'.repeat(32);
const old = Date.now() - 3 * 60000;
const entry = (sequence, event, machine = 'laptop') => ({ id: { author: [9], sequence }, machine, timestamp: { millis: old, counter: sequence }, event, state: null, reason: null });
const option = (label) => ({ label, description: `About ${label}` });
const two = entry(1, { dialog: { from: 'api', ask: { questions: [
  { text: 'Which colour?', header: 'Colour', several: false, options: [option('Red'), option('Blue')] },
  { text: 'Which extras?', header: 'Extras', several: true, options: [option('Logo'), option('Map')] },
] } } });
const command = entry(2, { dialog: { from: 'api', ask: { permission: { tool: 'Bash', detail: 'npm test', is_cut: false } } } });
const message = entry(3, { message: { from: { agent: 'docs' }, to: { agent: 'api', machine: 'desk' }, machine: [1], team: null, text: 'Hello', attachments: [], reply_to: null, hops: 0 } }, 'desk');
const asks = entry(4, { question: { from: 'docs', text: 'Which price list?', why: '', options: ['New'] } }, 'desk');
const item = (kind, one, room = HOME) => ({ room, room_name: room === HOME ? 'home' : 'office', what: { kind, item: one } });
const all = [item('approval', message), item('question', asks, OFFICE), item('dialog', command), item('dialog', two)];
const machine = (name) => ({ id: [name.length], name, online: true, is_this: name === 'desk', agents: [{ name: 'api', title: '', status: 'idle', policy: { policy: 'ask', source: 'default' } }] });
const show = (items = all) => {
  context.given = {
    room: 'home', pin_set: false, approvals: [message], questions: [], dialogs: [two, command], transfers: [], phones: [], machines: [machine('desk'), machine('laptop')],
    rooms: [{ id: HOME, name: 'home', is_shown: true, is_own: true }, { id: OFFICE, name: 'office', is_own: true }], roles: { leading: { state: 'here' }, order: [] },
  };
  context.items = structuredClone(items);
  run(`Object.assign(state, { connection: 'online', phase: 'ready', status: given, view: 'Home' }); here.id = '${HOME}'; cardsMoved = 0; fillInbox(items, false); inbox.moved = 0`);
};
const view = () => run("h('div', null, homeView())");
const buttonOf = (label) => view().all((node) => node.tag === 'button' && node.text === label)[0] || assert.fail(`no ${label} in ${view().text}`);
const press = (label) => buttonOf(label).onclick();
const cards = () => view().all((node) => node.attributes['data-card']).map((node) => node.attributes['data-card']);
const has = (...texts) => { const { text } = view(); texts.forEach((one) => assert.ok(text.includes(one), `${one} in ${text}`)); };
const hasNot = (...texts) => { const { text } = view(); texts.forEach((one) => assert.ok(!text.includes(one), `${one} in ${text}`)); };
const mark = (key) => {
  view();
  document.activeElement = made.get(`card ${key}`);
  run('restUntil = 0; turnedAt = 0');
};
const [CLAUDE, COMMAND, MESSAGE, QUESTION] = ['9.1', '9.2', '9.3', '9.4'].map((key) => key.replace(/^9/, '09'));

// On a wide screen all groups are there, in one order, and Claude looks like nothing else.
show();
assert.deepEqual(cards(), [QUESTION, CLAUDE, COMMAND, MESSAGE]);
has('Inbox', '4 waiting', 'All 4', 'Claude asks 2', 'Permissions 1', 'Between agents 1', 'Rooms: all 4', 'Machines: all 4', 'stands still for 3 min', 'About 7 min are left');
assert.equal(view().all((node) => (node.attributes.class || '').includes('of-claude')).length, 1);

// Too many messages to allow: one press asks for the change of the room, and only there.
run('proposed = []; var proposeBefore = propose; propose = (change) => { proposed.push(change); }');
press('Let your agents talk to each other');
assert.deepEqual(plain(run('proposed')), [{ change: 'approval', of: 'room', policy: 'auto' }]);
run('propose = proposeBefore');
show([item('approval', message, OFFICE)]);
hasNot('Let your agents talk to each other');
has("set the receiving agent's policy to Auto");
show();

// The choices work together, and each says how much it has.
press('Claude asks 2');
assert.deepEqual(cards(), [QUESTION, CLAUDE]);
has('Rooms: all 2', 'Permissions 1');
press('Rooms: all 2');
run(`state.menu.choose('${OFFICE}')`);
assert.deepEqual(cards(), [QUESTION]);
has('office 1', 'Claude asks 1', 'All 1');
// Once nothing is left of what was chosen, the others are there again.
show(all.filter(({ room }) => room === HOME));
assert.deepEqual(cards(), [CLAUDE]);
show([item('approval', message)]);
assert.deepEqual(cards(), [MESSAGE]);
hasNot('All 1', 'Previous');

// A page that was just opened knows only its own room first. It still begins with the first.
context.innerWidth = 360;
run("Object.assign(inbox, { at: null, group: '', from: '', machine: '', items: null })");
context.first = context.given;
run("Object.assign(state, { status: { ...first, dialogs: [] } })");
view();
assert.equal(run('inbox.at'), null);
show();
assert.deepEqual(cards(), [QUESTION]);

// A phone has one card at a time. Buttons and a finger lead to the others.
context.innerWidth = 360;
run("Object.assign(inbox, { at: null, group: '', from: '', machine: '' })");
show();
assert.deepEqual(cards(), [QUESTION]);
has('1 of 4', 'All 4', 'Which price list?');
assert.ok(buttonOf('Previous').attributes['aria-disabled']);
press('Next');
assert.deepEqual(cards(), [CLAUDE]);
const finger = (x, y, pointerType = 'touch') => {
  const target = new Node();
  target.closest = (what) => (what === '.home-cards' ? target : null);
  for (const act of heard.pointerdown) act({ target, pointerType, pointerId: 7, clientX: 300, clientY: 300 });
  for (const act of heard.pointerup) act({ target, pointerType, pointerId: 7, clientX: x, clientY: y });
};
finger(100, 310);
assert.deepEqual(cards(), [COMMAND]);
finger(290, 100);
finger(100, 300, 'mouse');
assert.deepEqual(cards(), [COMMAND]);
finger(480, 300);
assert.deepEqual(cards(), [CLAUDE]);
// What was answered makes room for the one after it, in the same place.
show(all.filter(({ what }) => what.item !== two));
assert.deepEqual(cards(), [COMMAND]);
// Another view leads to what it names.
show();
run("state.view = 'Agents'; openWaitingCard(blocking().find(({ what }) => what.kind === 'approval'))");
assert.deepEqual(cards(), [MESSAGE]);

// The keys: a number chooses, and Enter goes on and sends at the end.
context.innerWidth = 1280;
show();
mark(CLAUDE);
const key = (name) => run(`pageKey({ key: '${name}' })`);
assert.equal(key('2'), true);
assert.equal(run('state.view'), 'Home');
has('Question 1 of 2', 'Still without an answer: question 2.');
mark(CLAUDE);
key('Enter');
has('Question 2 of 2');
mark(CLAUDE);
for (const name of ['1', '2', '1', '9']) key(name);
has('Claude goes on with it at once');
key('Enter');
assert.deepEqual(plain(context.acted.at(-1).body.reply), { picks: [{ options: [1], other: '', notes: '' }, { options: [1], other: '', notes: '' }] });
// In a text field Enter goes on too, but not with Shift or while a word is composed.
run('turnedAt = 0');
const fields = view().all((node) => (node.attributes.class || '') === 'asks')[0];
const inText = (more) => fields.onkeydown({ key: 'Enter', preventDefault() {}, target: { type: 'textarea' }, ...more });
const sent = context.acted.length;
inText({ shiftKey: true });
inText({ isComposing: true });
assert.equal(context.acted.length, sent);
inText({});
assert.equal(context.acted.length, sent + 1);
// Right after a card came into place, and without a marked one, a number chooses nothing.
run('restUntil = Date.now() + 1000');
key('1');
assert.deepEqual(plain(run(`talk.picks.get('${CLAUDE}')[1].options`)), [1]);
document.activeElement = new Node();
key('2');
assert.equal(run('state.view'), 'Messages');

// What was answered stays for 10 minutes, with who and where.
show();
run("noteMine(acted.at(-1)); noteMine({ kind: 'decide', change: { message: '09.3', allow: false } })");
context.end = { ...entry(50, { dialog_closed: { dialog: command.id, how: 'terminal' } }), key: '09.50' };
run('log.sorted = [end]');
show([]);
has('Nothing waits for you', 'Answered', 'You answered here: Blue · Map', 'Denied here', 'Answered in its terminal', 'Settled on another screen');
const reply = { ...entry(60, { dialog_answer: {} }, 'station'), key: '09.60' };
Object.assign(context, { reply });
context.end.event.dialog_closed.how = { murmur: reply.id };
run("log.items.set('09.60', reply)");
has('Answered by you on station');
run('for (const one of inbox.answered) one.at -= 11 * MINUTE');
hasNot('Answered by you');

// The former names still find it.
assert.equal(run("nameOfView('Home') + viewCalled('Approvals') + viewCalled('Inbox')"), 'InboxHomeHome');
for (const name of ['home', 'inbox', 'approvals']) assert.ok(run(`find({ purpose: 'go', query: '${name}' })`).some(({ view: found }) => found === 'Home'), name);
console.log('the Inbox groups, chooses, turns and keeps what was answered');
