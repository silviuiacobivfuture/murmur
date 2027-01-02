// Presses the buttons of the cards for dialogs, new devices and the lead,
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
for (const script of ['src/own.rs', 'src/sheets.rs']) run(`(() => { ${filesOf(script).map((path) => fs.readFileSync(path, 'utf8')).join('\n')} })()`);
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
const serving = (name, more = {}) => ({ name, is_this: name === 'desk', online: true, url: `http://${name}.example:47801/`, able: true, never: false, ...more });
const page = (more = {}) => ({
  on: true, machine: 'desk', is_here: true, since: 1, picked: null, machines: [serving('desk'), serving('laptop'), serving('nas', { online: false })], new: [], ...more,
});
const leading = (state, more) => ({ state, agent: { agent: 'lead', machine: 'desk' }, since: 1, restartable: false, failure: null, ...more });
let status;
const show = (changes = {}) => {
  status = {
    room: 'office', pin_set: false, approvals: [], questions: [], phones: [], transfers: [], dialogs: [],
    machines: [machine('desk', {}), machine('laptop', { start_allowed: true }), machine('nas', null)],
    rooms: [{ id: 'a'.repeat(32), name: 'office', is_shown: true, is_own: true }, { id: 'b'.repeat(32), name: 'home', is_own: true }],
    roles: { page_url: null, page: page(), leading: { state: 'here' } }, ...changes,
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

// A device that signed in is told in the Inbox, and above every other page.
const device = { at: Date.now() - 120000, device: [7, 7], name: 'tablet', from: '100.64.0.77', machine: 'laptop' };
const signedIn = (more = {}) => show({ phones: ['pixel', 'tablet'], roles: { page_url: null, page: page({ new: [device] }), leading: { state: 'here' } }, ...more });
signedIn();
run("state.phone = 'pixel'");
has(draw('needsLook()'), 'tablet signed in on the page', 'from 100.64.0.77', 'If that was not you');
for (const view of ['Agents', 'Settings']) {
  run(`state.view = '${view}'`);
  // One line everywhere. What it means is behind that.
  for (const width of [390, 1280]) {
    context.innerWidth = width;
    has(draw('topLine()'), 'tablet signed in on the page', 'Look at it');
  }
}
context.innerWidth = 390;
run('openDevice(newDevices()[0])');
const told = draw('deviceView(state.overlay)');
has(told, 'typed the password of murmur', 'at the address of laptop', 'choose a new password');
press(told, 'That was me');
assert.deepEqual([last().path, last().body], ['web', { ask: 'known', device: [7, 7] }]);
press(draw('deviceView(state.overlay)'), 'That was not me');
assert.deepEqual([last().path, last().body], ['revoke', { phone: 'tablet' }]);
// A device cannot say about itself that the Human knows it.
signedIn();
run("state.phone = 'tablet'");
assert.equal(run('newDevices().length'), 0);
assert.ok(!run("deviceView({ key: '[7,7]' })"));
run("state.phone = 'pixel'");

// The lead is away: each way out, and only where it is possible.
const away = (more, changes) => {
  show({ roles: { ...status.roles, leading: leading('away', more) }, ...changes });
  return draw('leadCard(rolesNow())');
};
let gone = away();
assert.equal(run("waitingIn('Home')"), 1);
has(gone, 'The lead is away', 'lead@desk', 'Wait for it', 'Choose another agent', 'Start a new one', 'It gets a summary');
// No list of machines: the sheet asks for what is missing.
hasNot(gone, 'Start it again', 'does not allow it yet', 'needs a newer murmur');
press(gone, 'Wait for it');
assert.deepEqual([last().path, last().body], ['wait', {}]);
press(away({ restartable: true }), 'Start it again');
assert.deepEqual([last().path, last().body], ['restart', { agent: { agent: 'lead', machine: 'desk' } }]);
has(away({ failure: { code: 'start.folder', message: 'this folder cannot be used', why: 'it is gone', fix: 'choose another' } }), 'The last start did not work', 'choose another');
// If no machine can start one, each says what it needs, with its own button.
const bare = (name) => {
  const one = machine(name, {}, { agents: [] });
  one.facts.tools = { claude: 'no_plugin' };
  return one;
};
gone = away({ removed: true }, { machines: [bare('desk')] });
has(gone, 'No machine can start a new one now', 'Claude Code on desk does not know murmur', 'murmur plugin install');
hasNot(gone, 'Start a new lead', 'Choose another agent');
// One that the Human removed is not away.
gone = away({ removed: true });
has(gone, 'This room has no lead', 'You removed lead@desk', 'Nobody gives out work here now.', 'Start a new lead', 'Choose another agent');
hasNot(gone, 'The lead is away', 'Wait for it');
press(gone, 'Nobody for now');
assert.deepEqual([last().path, last().body], ['wait', {}]);
gone = draw("leadCard(rolesNow(), 'b'.repeat(32))");
has(gone, 'Choose who leads', 'Goes to home');
hasNot(gone, 'Wait for it', 'Start a new one');
gone = away({}, { rooms: [{ id: 'a'.repeat(32), name: 'office', is_shown: true, is_own: false, owner: 'ann' }] });
has(gone, 'belongs to ann');
hasNot(gone, 'Wait for it', 'Start a new one');
// What is missing if nobody can lead, and why another one leads.
show({ roles: { ...status.roles, leading: { ...leading('away'), missing: 'The room has no PIN.' } } });
has(draw('leadCard(rolesNow())'), 'murmur found nobody to lead', 'The room has no PIN.');
show({ roles: { ...status.roles, leading: { state: 'here' }, lead_change: { at: 5, before: { agent: 'api', machine: 'desk' }, why: 'machine_away', started: false, words: 'web@laptop leads. It took over as the lead, because desk cannot be reached.' } } });
// The choice of a lead is a part of the page of a room.
run('var chooseLead = () => null');
has(draw('leadSettings()'), 'because desk cannot be reached', 'Show the notes');
show({ roles: { ...status.roles, leading: { state: 'starting', machine: 'laptop' } } });
has(draw('homeView()'), 'A new lead is starting on laptop');

// Settings: which machine serves the page, which may, and who is signed in.
show({ roles: { ...status.roles, leading: leading('waiting') } });
assert.equal(run("waitingIn('Home')"), 0);
has(draw('leadSettings()'), 'another one takes over by itself', 'Notes for the next lead', 'May start Claude on desk', 'You are waiting for the lead', 'laptop allows it.');
const web = (more = {}) => {
  show({ web: 'http://desk.example:47801/', phones: ['pixel', 'tablet'], devices: [{ name: 'tablet', since: 1, through: 'laptop', used: 2 }], visits: [], ...more });
  return draw('sheets.made.mobileSettings(state.status)');
};
let settings = web();
has(settings, 'Served by desk', 'murmur picked it', 'takes over in about 10 seconds', 'http://laptop.example:47801/', 'Signed-in devices', 'on laptop', 'This device');
settings.all((node) => node.attributes.id === 'page-machine')[0].onclick();
assert.deepEqual(plain(run('state.menu.options')).map(([name]) => name), [null, 'desk', 'laptop', 'nas']);
run("state.menu.choose('laptop')");
assert.deepEqual([last().path, last().body], ['web', { ask: 'move', to: 'laptop' }]);
settings.all((node) => node.attributes.id === 'may-laptop')[0].onchange({ target: { checked: false } });
assert.deepEqual([last().path, last().body], ['web', { ask: 'never', machine: 'laptop', never: true }]);
press(web(), 'End all others');
press(draw('confirmView(state.overlay)'), 'End all others');
assert.deepEqual([last().path, last().body], ['web', { ask: 'end_all' }]);
web().all((node) => node.attributes['aria-label'] === 'End tablet')[0].onclick();
press(draw('confirmView(state.overlay)'), 'End device');
assert.deepEqual([last().path, last().body], ['revoke', { phone: 'tablet' }]);

// Every kind of action says what became of it.
for (const kind of Object.keys(plain(run('CARD_TEXTS')))) {
  context.action = { kind, agent: 'api', who: 'api', reply: { allow: true }, to: 'laptop', machine: 'laptop', allow: true, allowed: true, key: 'SHOP-1', said: 'Finished', version: '0.4.1', name: 'work', own: 'hotkeys' };
  for (const said of [run('failedText(action)'), run('doneText(action, null)')]) assert.ok(said && !/undefined|null|PIN/.test(said), `${kind}: ${said}`);
}

// The sheet for the phone: while the page is off, one press turns it on and shows it.
show({ web: null });
run('sheets.made.openOnPhone()');
press(draw('sheets.made.addressView(state.overlay)'), 'Turn on and show');
assert.deepEqual([last().path, last().body], ['page', { enabled: true }]);
