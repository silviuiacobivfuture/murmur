// Presses the buttons of the cards for dialogs, takeovers and the lead,
// and checks what the page then asks the computer for. Only what these views
// need of a browser is imitated.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) {
    Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } });
  }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) {
    assert.ok(!name.startsWith('on'), `browsers block ${name} as an attribute`);
    this.attributes[name] = value;
  }
  addEventListener() {}
  cloneNode() { return this; }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(' ').replace(/\s+/g, ' ').trim(); }
  all(test) { return [...(test(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.all(test))]; }
}

const context = vm.createContext({
  Node, URL, console, setInterval() {}, setTimeout, clearTimeout, draw() {},
  document: {
    createElement: (tag) => Object.assign(new Node(), { tag }), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), querySelector: () => ({}), addEventListener() {},
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener() {},
  navigator: { platform: 'Linux', userAgent: '' },
  location: { hash: '', href: 'https://desk.example/' },
  innerWidth: 390,
});
context.window = context;
const filesOf = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const listed = filesOf('src/assets.rs');
assert.equal(listed.pop(), 'page/start.js');
vm.runInContext([...listed, ...filesOf('src/inbox.rs'), 'page/room/leading.js'].map((path) => fs.readFileSync(path, 'utf8')).join('\n'), context);
const run = (code) => vm.runInContext(code, context);
const plain = (value) => JSON.parse(JSON.stringify(value));

// Every action that was started, instead of sending it.
context.acted = [];
run('act = (action) => { acted.push(action); }');
const last = () => plain(context.acted.at(-1));
const draw = (code) => run(`h('div', null, ${code})`);
const buttonOf = (view, label) => {
  const [found] = view.all((node) => node.tag === 'button' && node.text.startsWith(label));
  assert.ok(found, `${label} in ${view.text}`);
  return found;
};
const press = (view, label) => buttonOf(view, label).onclick();
const has = (view, ...texts) => texts.forEach((text) => assert.ok(view.text.includes(text), `${text} in ${view.text}`));
const hasNot = (view, ...texts) => texts.forEach((text) => assert.ok(!view.text.includes(text), `${text} in ${view.text}`));

const facts = (roles) => ({ version: '0.3.0', update: null, subagents: {}, restartable: [], roles });
const machine = (name, roles, more = {}) => ({
  id: [...name].map((letter) => letter.charCodeAt(0)), name, online: true, is_this: name === 'desk', is_foreign: false,
  facts: facts(roles && { able: true, start_allowed: false, asks_permission: true, ...roles }),
  agents: [{ name: 'api', title: '', status: 'idle', folder: `/home/ann/${name}`, policy: { policy: 'ask', source: 'default' } }], ...more,
});
const holder = (name, more = {}) => ({ machine: name, is_chosen: true, state: 'here', standing_in: null, ...more });
const leading = (state, more) => ({ state, agent: { agent: 'lead', machine: 'desk' }, since: 1, restartable: false, failure: null, ...more });
let status;
const show = (changes = {}) => {
  status = {
    room: 'office', pin_set: false, approvals: [], questions: [], phones: [], transfers: [], dialogs: [], role_requests: [],
    machines: [machine('desk', {}), machine('laptop', { start_allowed: true }), machine('nas', null)],
    rooms: [{ id: 'a'.repeat(32), name: 'office', is_shown: true, is_own: true }, { id: 'b'.repeat(32), name: 'home', is_own: true }],
    roles: { main: holder('desk'), page_url: null, order: ['laptop', 'nas'], home: holder('desk'), leading: { state: 'here' } }, ...changes,
  };
  context.given = status;
  run("Object.assign(state, { connection: 'online', phase: 'ready', status: given, view: 'Home', unlocked: false }); here.id = 'a'.repeat(32); settleDialogs(given); cardsMoved = 0");
};

const entry = (sequence, event) => ({ id: { author: [9], sequence }, machine: 'laptop', timestamp: { millis: 1, counter: 0 }, event });
const ask = (sequence, what) => entry(sequence, { dialog: { from: 'api', ask: what } });
const option = (label) => ({ label, description: `About ${label}` });
const questions = ask(1, {
  questions: [
    { text: 'Which one?', header: 'One', several: false, options: [option('Red'), option('Blue')] },
    { text: 'Which ones?', header: 'Many', several: true, options: [option('North'), option('South'), option('East')] },
    { text: 'What name?', header: 'Name', several: false, options: [] },
  ],
});
context.item = questions;

// Every question needs an answer, and what was picked stays when it is drawn again.
show({ dialogs: [questions] });
const cards = () => draw("[blocking().map((entry) => waitingCard(entry)), endedCards()]");
const inputs = () => cards().all((node) => node.tag === 'input');
const areas = () => cards().all((node) => node.tag === 'textarea');
const pick = (place, checked = true) => inputs()[place].onchange({ target: { checked } });
const write = (place, value) => areas()[place].oninput({ target: { value } });
const isOpen = () => !buttonOf(cards(), 'Send answers').attributes['aria-disabled'];
const turn = (label) => press(cards(), label);
const ready = () => run('turnedAt = 0');
has(cards(), 'api@laptop asks you 3 questions', 'stands still for', 'Question 1 of 3 · One · choose one', 'About Blue', 'Still without an answer: questions 1, 2, 3.');
hasNot(cards(), 'choose one or more', 'Send answers');
pick(0);
pick(1);
turn('Next question');
has(cards(), 'Question 2 of 3 · Many · choose one or more');
pick(2);
pick(0);
turn('Next question');
assert.ok(!isOpen());
write(0, ' Finch ');
has(cards(), 'goes on with it at once');
assert.ok(isOpen());
show({ dialogs: [structuredClone(questions)] });
assert.ok(isOpen());
// An answer in one's own words replaces a single choice, and adds to several. The names
// of the questions lead back to them.
turn('One');
has(cards(), 'Question 1 of 3');
pick(2);
hasNot(cards(), 'Send answers');
has(cards(), 'Still without an answer: question 1.');
write(0, 'Green, "dark"');
press(cards(), 'Add a note');
write(1, 'Not too bright');
// All have an answer, so they can go from any question.
assert.ok(isOpen());
turn('Next question');
pick(3);
write(0, 'West');
// A second press on the same place sends nothing.
const before = context.acted.length;
press(cards(), 'Send answers');
assert.equal(context.acted.length, before);
ready();
press(cards(), 'Send answers');
assert.deepEqual(last().body, {
  dialog: questions.id,
  reply: { picks: [
    { options: [], other: 'Green, "dark"', notes: 'Not too bright' }, { options: [0, 2], other: 'West', notes: '' }, { options: [], other: 'Finch', notes: '' },
  ] },
});
assert.equal(last().path, 'dialog');
// Nothing is sent right after the cards moved under the finger.
const count = context.acted.length;
run('cardsMoved = Date.now()');
press(cards(), 'Send answers');
assert.equal(context.acted.length, count);

// An answer from the terminal ends it here, and says what became of the draft.
show({ dialogs: [] });
context.end = entry(5, { dialog_closed: { dialog: questions.id, how: 'terminal' } });
run('log.sorted = [end]');
has(cards(), 'Settled: api@laptop asks you 3 questions', 'It was answered in the terminal. What you chose here was not sent.');
press(cards(), 'OK');
assert.equal(cards().text, '');
// The Human's own answer does not come back as news.
show({ dialogs: [questions] });
run("dialogAnswered({ key: idOf(item.id) })");
show({ dialogs: [] });
assert.equal(cards().text, '');

// Answered from another room, the draft stays with that one.
run("dialogCard(item, 'b'.repeat(32))").all((node) => node.tag === 'input')[1].onchange({ target: { checked: true } });
assert.equal(run('talk.picks.size'), 0);
assert.equal(run("here.elsewhere.get('b'.repeat(32)).picks.size"), 1);
has(draw("waitingCard({ room: 'b'.repeat(32), what: { kind: 'dialog', item } })"), 'api on laptop asks you 3 questions');

// A permission shows everything, and says so if it cannot.
const permission = (detail, isCut, tool = 'Bash') => ask(2, { permission: { tool, detail, is_cut: isCut } });
const command = 'echo start\n'.repeat(900);
show({ dialogs: [permission(command, false)] });
has(cards(), 'wants to run a command', 'The whole command, 901 lines', 'It happens now on laptop, this one time', 'It does not happen', 'within 10 minutes, murmur denies it');
assert.equal(cards().all((node) => node.tag === 'pre')[0].kids[0].data, command);
hasNot(cards(), 'You do not see everything', 'invisible characters', 'PIN');
press(cards(), 'Allow once');
assert.deepEqual(last().body.reply, { allow: true });
press(cards(), 'Deny');
assert.deepEqual(last().body.reply, { allow: false });
show({ pin_set: true, dialogs: [permission('rm \u202ea', true, 'constructor')] });
const { text } = cards();
assert.ok(text.indexOf('You do not see everything') < text.indexOf('Allow anyway'), text);
has(cards(), 'wants to use constructor', 'Only a part of', 'invisible characters', 'Needs your PIN');

// A takeover is in the Inbox, and above every other page.
const request = (more) => ({
  id: { author: [7], sequence: 3 }, role: 'main', from: 'laptop', holder: 'desk', to: 'laptop', at: Date.now() - 60000,
  holder_accepted: false, receiver_accepted: false, is_side: true, is_page: true, ...more,
});
const takeover = (more) => {
  show({ role_requests: [request(more)] });
  return draw('takeoverCard(state.status.role_requests[0])');
};
let moving = takeover();
has(moving, 'Make laptop the main machine?', 'laptop serves it, and desk does not', 'open for about 9 more min', 'Accept for both machines', 'Nothing changes', 'An agent can also ask');
press(moving, 'Accept for both machines');
assert.deepEqual([last().path, last().body], ['answer', { id: request().id, allow: true }]);
press(moving, 'Refuse');
assert.equal(last().body.allow, false);
has(draw('homeView()'), 'Changes and tasks', 'Make laptop the main machine?', 'Accept for both machines');
assert.equal(run("waitingIn('Home')"), 1);
assert.equal(run('topLine()'), null);
for (const view of ['Agents', 'Settings']) {
  run(`state.view = '${view}'`);
  // One line everywhere. What it means is behind that.
  for (const width of [390, 1280]) {
    context.innerWidth = width;
    has(draw('topLine()'), 'Make laptop the main machine?', 'Answer');
  }
}
context.innerWidth = 390;
has(draw("takeoverView({ key: idOf(state.status.role_requests[0].id) })"), 'Accept for both machines');
assert.ok(!run("takeoverView({ key: 'gone' })"));
moving = takeover({ role: 'home', is_page: false });
has(moving, 'Start new leads of the room office on laptop?', 'Accept for desk', 'until you accept it in murmur on laptop too');
hasNot(moving, 'Accept for both');
has(takeover({ is_page: false, receiver_accepted: true }), 'laptop accepted already');
moving = takeover({ is_page: false, is_side: false, holder_accepted: true });
has(moving, 'Accept it in murmur on laptop.', 'cannot accept it here');
hasNot(moving, 'Accept for', 'Refuse');
press(moving, 'Withdraw');
assert.equal(last().path, 'cancel');
// The main machine is gone, and the phone is on the page of its stand-in.
moving = takeover({ holder_away: true });
has(moving, 'Accept without desk', 'desk cannot be reached', 'it finds laptop in its place', 'An agent can also ask');
hasNot(moving, 'Accept for both');
press(moving, 'Accept without desk');
assert.deepEqual([last().path, last().body.allow], ['answer', true]);
moving = takeover({ holder_away: true, is_page: false, is_side: false });
has(moving, 'on the page of laptop', 'Withdraw');
hasNot(moving, 'Accept without', 'Refuse');
moving = takeover({ holder_accepted: true, receiver_accepted: true });
has(moving, 'It is moving now');
hasNot(moving, 'Accept for', 'Refuse');

// The lead is away: each way out, and only where it is possible.
const away = (more, changes) => {
  show({ roles: { ...status.roles, leading: leading('away', more) }, ...changes });
  return draw('leadCard(rolesNow())');
};
let gone = away();
assert.equal(run("waitingIn('Home')"), 1);
has(gone, 'The lead is away', 'lead@desk', 'Wait for it', 'Choose another', 'Start on laptop', 'It gets a summary', 'desk does not allow it yet', 'nas needs a newer murmur');
hasNot(gone, 'Start it again', 'Start on desk');
press(gone, 'Wait for it');
assert.deepEqual([last().path, last().body], ['wait', {}]);
press(gone, 'Start on laptop');
assert.deepEqual([last().path, last().body], ['start', { machine: 'laptop', folder: null }]);
run("talk.begin = { machine: 'laptop', folder: '/home/ann/laptop' }");
press(draw('leadCard(rolesNow())'), 'Start on laptop');
assert.equal(last().body.folder, '/home/ann/laptop');
press(away({ restartable: true }), 'Start it again');
assert.deepEqual([last().path, last().body], ['restart', { agent: { agent: 'lead', machine: 'desk' } }]);
has(away({ failure: { code: 'start.folder', message: 'this folder cannot be used', why: 'it is gone', fix: 'choose another' } }), 'The last start did not work', 'choose another');
gone = away({}, { machines: [machine('desk', {}), machine('nas', null)] });
has(gone, 'You have to allow that once');
press(gone, 'Allow it on desk');
assert.deepEqual([last().path, last().body], ['allow', { allowed: true }]);
gone = draw("leadCard(rolesNow(), 'b'.repeat(32))");
has(gone, 'Wait for it', 'Goes to home');
hasNot(gone, 'Start on');
gone = away({}, { rooms: [{ id: 'a'.repeat(32), name: 'office', is_shown: true, is_own: false, owner: 'ann' }] });
has(gone, 'belongs to ann');
hasNot(gone, 'Wait for it', 'Start on');
// What is missing if nobody can lead, and why another one leads.
show({ roles: { ...status.roles, leading: { ...leading('away'), missing: 'The room has no PIN.' } } });
has(draw('leadCard(rolesNow())'), 'murmur found nobody to lead', 'The room has no PIN.');
show({ roles: { ...status.roles, leading: { state: 'here' }, lead_change: { at: 5, before: { agent: 'api', machine: 'desk' }, why: 'machine_away', started: false, words: 'web@laptop leads. It took over as the lead, because desk cannot be reached.' } } });
has(draw('leadSettings()'), 'because desk cannot be reached', 'Show the notes');
show({ roles: { ...status.roles, leading: { state: 'starting', machine: 'laptop' } } });
has(draw('homeView()'), 'A new lead is starting on laptop');

// Settings: who can have a role, the order, and what happens during a request.
show({ roles: { ...status.roles, leading: leading('waiting') } });
assert.equal(run("waitingIn('Home')"), 0);
let settings = draw('[mainSettings(), leadSettings()]');
has(settings, 'Main machine desk', 'another one takes over by itself', 'Notes for the next lead', 'May start Claude on desk', 'You are waiting for the lead', 'laptop allows it.');
press(settings, 'Move to');
assert.deepEqual(plain(run('state.menu.options')).map(([name]) => name), ['laptop']);
run("state.menu.choose('laptop')");
assert.deepEqual([last().path, last().body], ['role', { role: 'main', to: 'laptop' }]);
settings.all((node) => node.attributes['aria-label'] === 'Move laptop down')[0].onclick();
assert.deepEqual(last().body, { order: ['nas', 'laptop'] });
show({ role_requests: [request()] });
has(draw('mainSettings()'), 'Answer the request');
show({ roles: { ...status.roles, main: holder('laptop', { state: 'replaced', standing_in: 'desk' }) } });
has(draw('topLine()'), 'desk stands in for laptop');

// Every kind of action says what became of it.
context.request = request();
for (const kind of Object.keys(plain(run('CARD_TEXTS')))) {
  context.action = { kind, agent: 'api', who: 'api', reply: { allow: true }, role: 'home', to: 'laptop', machine: 'laptop', request: context.request, allow: true, allowed: true, key: 'SHOP-1', said: 'Finished', version: '0.4.1' };
  for (const said of [run('failedText(action)'), run('doneText(action, null)')]) assert.ok(said && !/undefined|null|PIN/.test(said), `${kind}: ${said}`);
}
