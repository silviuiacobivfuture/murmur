// The way of work of a project, its checks, moving tasks, and the search with what was
// decided. `murmur-window/tests/way.rs` does the same in the window. The daemon is imitated.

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
const searches = [];
const fetch = async (path, { body, signal }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '');
  const read = body && JSON.parse(body);
  if (!['status', 'inbox', 'history'].includes(name)) asked.push([name, read]);
  if (read && read.ask === 'words') searches.push([read.text, signal]);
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
const byId = (tree, id) => tree.all.find((node) => node.attributes.id === id) || assert.fail(`nothing is called ${id}`);
const write = (tree, id, value) => byId(tree, id).oninput({ target: { value } });
const buttons = (tree) => tree.all.filter(({ nodeName }) => nodeName === 'button').map(nameOf);
const sent = () => asked.splice(0);

const api = { agent: 'api', machine: 'desk' };
const web = { agent: 'web', machine: 'laptop' };
const agent = (name) => ({ name, title: '', status: 'idle', policy: { policy: 'ask', source: 'default' } });
const machine = (id, name, agents, more) => ({ id: [id], name, online: true, is_this: id === 1, agents: agents.map(agent), ...more });
const task = (key, state, marks = [], more = {}) => ({ key, title: `People can use ${key}`, project: 'SHOP', state, marks: marks.map((mark) => (typeof mark === 'string' ? { mark } : mark)), worker: null, reviewer: null, since: 5, sent: true, ...more });
const SHOP = { id: 'p1', key: 'SHOP', name: 'Shop', review: null, open: 3 };
const status = {
  room: 'home', version: '0.4.0', problems: [], transfers: [], phones: [], approvals: [], questions: [], lead: api, pin_set: false,
  machines: [machine(1, 'desk', ['api']), machine(2, 'laptop', ['web'])],
  settings: { tasks: true, finisher: 'reviewer', lead_begins: false, approval: null, language: 'en', lacks: [], agents: [{ agent: api, roles: ['reviewer'], project: 'SHOP', counts: true }, { agent: web, roles: ['worker'], project: 'SHOP', counts: true }], projects: [SHOP] },
  tasks: [], plane: null,
};
const show = (more = {}) => {
  Object.assign(status, more);
  context.given = structuredClone(status);
  run('state.phase = "ready"; state.connection = "online"; state.status = given; state.unlocked = false');
};
answers.status = () => [200, { now: Date.now(), phone: 'p', unlocked: run('state.unlocked'), problems: [], status }];
answers.inbox = () => [200, { items: run('inbox.items') || [], more: false }];
answers.history = () => [200, []];

for (const part of ['extra', 'flow', 'seek']) vm.runInContext(`(() => {\n${text(listed(`src/${part}.rs`))}\n;Object.assign(globalThis.inside = globalThis.inside || {}, { ${{ extra: 'TASK_WRITES, taskTimes: { long, lengthOf, dayEnd, saidTimes, priorityBadge, hasPlan }', flow: 'movesOf, stepStage, isLooser, ALL_CHECKS, wayWords, gatesPart, isPastGate, setGate, passOnce', seek: 'aroundWords' }[part]} }); })()`, context);
const { inside } = context;
// Later parts of a room that are only named here.
context.toggleMenu = (menu) => { context.menu = menu; };

const at = Date.now() - 7_200_000;
const bank = task('SHOP-43', 'to_do', [], { place: { risk: 'money', asks_first: 'money can be lost', part_of: 'SHOP-40' } });
const basket = task('SHOP-14', 'in_work', [], { worker: web });
const flow = {
  project: 'SHOP', name: 'Shop', rules: { preset: 'normal', checks: [] }, trend: null,
  stages: [['to_do', [bank]], ['in_work', [basket]], ['review', []], ['you', []], ['done', []]].map(([stage, tasks]) => ({ stage, count: tasks.length, usual_ms: null, tasks: tasks.map((info) => ({ ...info, entered: at, rounds: 0, turn: null })) })),
  goals: [], people: [{ agent: web, roles: ['worker'], doing: ['SHOP-14'], reviewing: [], away: false }],
  for_you: [{ key: 'SHOP-43', what: 'allow', since: at }], stuck: [{ key: 'SHOP-14', why: 'outside', what: '`the texts`', since: at }],
};
const failed = { code: 'daemon.down', message: 'murmur did not answer', why: 'it is off', fix: 'start it' };
answers['asks/task'] = ({ ask }) => (ask === 'flow' ? [200, { reply: 'flows', projects: [flow], lead: null, at: null, problem: null }] : [200, { reply: 'done' }]);
const project = (level, program = null) => show({ plane: { address: 'https://plane.example.com', workspace: 'shop', at: Date.now(), unsent: 0, problem: null }, tasks: [bank, basket],
  settings: { ...status.settings, projects: [{ ...SHOP, level, program }] } });
project({ preset: 'normal' });

// The picture says where tasks are, and whose turn it is.
run("showProject('SHOP')");
const view = () => drawn('extra.made.list()');
view();
await settled();
assert.deepEqual(sent().filter(([, body]) => body.ask === 'flow').length, 1, 'read once');
for (const said of ['Your turn (1)', 'Nobody begins it before you allow it.', 'The way of a task', 'Does not go on (1)', 'Who works here', 'Works on SHOP-14']) assert.ok(view().text.includes(said), said);
await settled();
assert.deepEqual(sent(), [], 'not again while nothing changed');

// Only where the state of a task lets it go, and a risky one is not given before the yes.
const moves = (one) => [...inside.movesOf(one).map(([stage, what, why]) => [stage, what, Boolean(why)].join(' '))];
assert.deepEqual(moves(basket), ['to_do stop false', 'done accept false']);
assert.deepEqual(moves(bank), ['later later false', 'in_work give true', 'done accept false']);
assert.deepEqual(moves({ ...bank, place: { goal: true } }), []);
const press_ = (key, more) => {
  let isUsed = false;
  inside.stepStage({ key, preventDefault() { isUsed = true; }, stopPropagation() {}, ...more }, basket, inside.movesOf(basket));
  return isUsed;
};
assert.ok(press_('m'));
assert.match(JSON.stringify(context.menu.options), /Take it back to To do.*Finish it.*Open the task/);
assert.ok(!press_('m', { ctrlKey: true }), 'the browser has its own');
assert.ok(press_('ArrowLeft', { altKey: true }));
assert.ok(run('Boolean(state.overlay)'), 'it asks why');
run('state.overlay = null');

// Stricter is at once. Looser, and any other command, says first what it means.
run("showProject('SHOP', 'checks')");
const levels = () => sent().filter(([, body]) => body.ask === 'levels').map(([, body]) => body);
const level = (tree, id) => byId(tree, `level-${id}`).onclick();
level(view(), 'strict');
await settled();
assert.deepEqual(levels(), [{ ask: 'levels', project: 'SHOP', set: { preset: 'strict' } }]);
project({ preset: 'strict' });
level(view(), 'off');
await settled();
assert.deepEqual(levels(), [], 'nothing before the yes');
assert.ok(run('Boolean(state.overlay)'));
run('state.overlay = null');
project({ preset: 'off' });
const turn = view().all.find((node) => node.attributes['aria-labelledby'] === 'check-review');
turn.onclick();
await settled();
assert.deepEqual(levels(), [{ ask: 'levels', project: 'SHOP', set: { preset: 'own', checks: ['review'] } }]);

// The same order of strictness as in murmur-proto, `Level::is_looser_than`.
const all = [...inside.ALL_CHECKS];
for (const [next, before, isIt] of [
  [{ preset: 'light' }, { preset: 'normal' }, true], [{ preset: 'normal' }, { preset: 'light' }, false], [{ preset: 'strict' }, { preset: 'normal' }, false],
  [{ preset: 'normal' }, { preset: 'strict' }, true], [{ preset: 'off' }, { preset: 'light' }, true], [{ preset: 'own', checks: all }, { preset: 'light' }, false],
  [{ preset: 'own', checks: all }, { preset: 'strict' }, true]]) assert.equal(Boolean(inside.isLooser(next, before)), isIt, JSON.stringify([next, before]));

// A text of an agent shows no marks. What is in code stays as it is.
for (const [written, shown] of [['Run `a**b` and **wait**', 'Run a**b and wait'], ['# Why\n```sh\nls\n```', 'Why\nls'], ['#12 is `ready`', '#12 is ready'], ['2 * 3', '2 * 3']]) {
  context.given = written;
  assert.equal(run('unmarked(given)'), shown);
}
assert.ok(!drawn("flowScript.made.way('SHOP')").text.includes('`'));

// The search asks once nothing more was typed, and shows what it found around the words.
const message = { id: { author: [2], sequence: 4 }, timestamp: { millis: at }, machine: 'laptop', event: { message: { from: { agent: 'web' }, to: api, machine: [1], group: null, reply_to: null, hops: 0, text: 'The `basket` keeps everything until tomorrow', attachments: [] } } };
answers['asks/find'] = ({ ask, before }) => (ask === 'past' ? [200, { reply: 'past', next: null, lines: [{ id: { author: [1], sequence: 9 }, at: { millis: at }, kind: 'decision', by: { by: 'you' }, machine: 'desk', what: 'allowed a task', note: 'It is `fine`', task: 'SHOP-43', unproven: true }] }]
  : before ? [500, failed] : [200, { reply: 'found', items: [message], tasks: [basket], next: { millis: 1 } }]);
run('openSeekView()');
const search = () => drawn("seekScript.made.view()");
assert.match(search().text, /Type at least two letters/);
write(search(), 'seek', 'b');
await new Promise((ok) => { setTimeout(ok, 280); });
assert.deepEqual(sent().filter(([path]) => path === 'asks/find'), []);
run("openSeekView('basket')");
search();
await settled();
assert.deepEqual(sent().filter(([path]) => path === 'asks/find').map(([, body]) => body), [{ ask: 'words', text: 'basket', before: null, limit: 30 }]);
for (const said of ['Tasks (1)', 'Messages and texts (1 so far)', 'The basket keeps', 'There may be more further back']) assert.ok(search().text.includes(said), said);
assert.equal(search().all.filter(({ nodeName }) => nodeName === 'mark')[0].text, 'basket');
press(search(), 'Look further back');
await settled();
assert.ok(search().text.includes('The search did not work'));
assert.ok(search().text.includes('Messages and texts'), 'what was found stays');

// The other rooms are asked once for the same words, and one that is locked says so.
run(`var before = state.status.rooms; state.status.rooms = [{ id: here.id, name: 'home' }, { id: 'b'.repeat(32), name: 'garden' }]`);
sent();
press(search(), 'All rooms');
answers['asks/find'] = () => [409, { code: 'control.locked', message: 'this needs the PIN', why: 'w', fix: 'f' }];
search();
await settled();
assert.match(search().text, /In your other rooms.*garden.*It is locked\. Open it to enter its PIN/);
search();
assert.equal(sent().filter(([path]) => path === 'asks/find').length, 1);
press(search(), 'This room');
assert.ok(!search().text.includes('In your other rooms'));
run('state.status.rooms = before');

// A new search ends the one before, which then shows nothing and no failure.
answers['asks/find'] = () => [200, { reply: 'found', items: [message], tasks: [basket], next: null }];
searches.length = 0;
run("openSeekView('bask')");
search();
run("openSeekView('basket')");
search();
run("seekScript.made.view()");
byId(search(), 'seek').onkeydown({ key: 'Enter' });
await settled();
assert.deepEqual(searches.map(([text, signal]) => [text, signal.aborted]), [['bask', true], ['basket', false]]);
assert.ok(!search().text.includes('The search did not work'));
assert.ok(search().text.includes('The basket keeps'));
sent();

// What was decided, with who might have been a program.
answers['asks/find'] = () => [200, { reply: 'past', next: null, lines: [{ id: { author: [1], sequence: 9 }, at: { millis: at }, kind: 'decision', by: { by: 'you' }, machine: 'desk', what: 'allowed a task', note: 'It is `fine`', task: 'SHOP-43', unproven: true }] }];
run("openSeekView(null, 'past')");
search();
await settled();
for (const said of ['Today', 'You', 'allowed a task', '“It is fine”', 'on desk', 'Without the PIN, so perhaps by a program', 'This is the beginning of what is kept.']) assert.ok(search().text.includes(said) || (said === 'Today' && search().text.includes('Yesterday')), said);
context.document.querySelector = (what) => (what === 'meta[name="guide"]' ? Object.assign(new Node('META'), { attributes: { content: 'https://example.com/guide' } }) : null);
assert.ok(drawn('seekScript.made.guide()').text.includes('Security and the PIN'));

// Locked: the way of work, the search and the history say so in the same words, ask
// nothing, and come by themselves after the unlock.
show({ pin_set: true });
Object.assign(answers, { 'asks/find': ({ ask }) => (run('state.unlocked') ? [200, ask === 'past' ? { lines: [], next: null } : { items: [], tasks: [], next: null }] : [409, { code: 'control.locked', message: 'this needs the PIN', why: 'the room has a PIN', fix: 'enter it' }]) });
const places = {
  way: [() => run("showProject('SHOP', 'way')"), view, 'asks/task'],
  find: [() => { run("openView('Search')"); press(search(), 'Search'); write(search(), 'seek', 'money back'); }, search, 'asks/find'],
  past: [() => press(search(), 'What was decided'), search, 'asks/find'],
};
for (const [name, [open, tree, path]] of Object.entries(places)) {
  // As in a room that was just opened: nothing is known of it.
  run('state.unlocked = false; here.turn += 1');
  sent();
  open();
  tree();
  // Longer than the search waits for the next letter.
  await new Promise((ok) => { setTimeout(ok, 300); });
  assert.ok(tree().text.includes('LockedThis needs the PIN of the room.Unlock'), `${name}: ${tree().text}`);
  assert.ok(!/control\.locked|Try again|not loaded|did not work/.test(tree().text), name);
  assert.deepEqual(sent().filter(([to]) => to === path), [], `${name} asks nothing while it is locked`);
  press(tree(), 'Unlock');
  assert.equal(run('state.overlay.purpose'), 'unlock');
  run('state.overlay = null; state.unlocked = true');
  tree();
  await settled();
  assert.ok(!tree().text.includes('This needs the PIN'), name);
  assert.ok(sent().some(([to]) => to === path), `${name} comes by itself`);
}
// The page can think that it is open, and the daemon says no.
const refused = [409, { code: 'control.locked', message: 'this needs the PIN', why: 'the room has a PIN', fix: 'enter it' }];
const allowed = answers['asks/find'];
answers['asks/find'] = () => refused;
press(search(), 'Read it again');
await settled();
assert.ok(search().text.includes('This needs the PIN of the room.') && !search().text.includes('control.locked'));
answers['asks/find'] = allowed;

// When agents write and test. The phase changes at once, and a wrong number is not sent.
run("showProject('SHOP', 'checks')");
project({ preset: 'normal' });
sent();
assert.ok(view().text.includes('When agents write and test'));
byId(view(), 'phase-test').onclick();
await settled();
const paces = () => sent().filter(([, body]) => body.ask === 'pace' && body.set).map(([, { project: key, set }]) => [key, { ...set }]);
assert.deepEqual(paces(), [['SHOP', { phase: 'test' }]]);

// Where the time went, with the one largest loss.
const { taskTimes } = inside;
assert.equal(taskTimes.long(80 * 60_000), '1 h 20 min');
for (const [typed, length] of [['90m', 90 * 60_000], ['2h', 7_200_000], ['61d', null], ['0h', null], ['x', null]]) assert.equal(taskTimes.lengthOf(typed), length, typed);
assert.equal(taskTimes.dayEnd('2027-01-05'), 1_799_193_599_999);
for (const wrong of ['2027-02-29', '2027-13-01', 'tomorrow', '']) assert.equal(taskTimes.dayEnd(wrong), null, wrong);
assert.deepEqual({ ...taskTimes.saidTimes({ due: '', expect: '90m' }, { due: 1_799_193_599_999 }) }, { due: 0, expect: 5_400_000 });

// How important a task is: shown with its state, and alone enough for a plan.
const badgeOf = (priority) => (taskTimes.priorityBadge({ priority }) || { text: '' }).text;
assert.deepEqual(['urgent', 'high', 'medium', 'low', 'none', 'constructor', undefined].map(badgeOf), ['Urgent priority', 'High priority', 'Medium priority', 'Low priority', '', '', '']);
const stated = (state, priority) => { context.task = { state, place: { priority } }; return run("timedState(task, 'To do')"); };
assert.deepEqual([stated('to_do', 'urgent'), stated('to_do', 'low'), stated('done', 'urgent')], ['To do, urgent', 'To do', 'To do']);
const empty = { goal: false, part_of: null, after: [], risk: null, due: '', expect: '', priority: 'none' };
assert.deepEqual([taskTimes.hasPlan(empty), taskTimes.hasPlan({ ...empty, priority: 'high' })], [false, true]);

// Each kind of request has a sign of its own, and what can go wrong comes first.
const signOf = (what) => { context.what = what; return run('signOf(what)'); };
const permits = (tool) => ({ kind: 'dialog', item: { event: { dialog: { ask: { permission: { tool } } } } } });
assert.deepEqual(['Bash', 'Edit', 'WebFetch', 'constructor'].map((tool) => signOf(permits(tool))), ['command', 'file', 'web', 'tool']);
assert.deepEqual([signOf({ kind: 'task', wish: 'finish', task: { place: { careful: 'money' } } }), signOf({ kind: 'task', wish: 'allow', task: {} }), signOf({ kind: 'approval' }), signOf({ kind: 'leaderless' })], ['money', 'allow', 'message', 'lead']);
assert.ok(run('Object.values(SIGNS).every(([glyph]) => ICONS[glyph])'));

// One check of one task: more at once, less only after the sheet, and never one it is past.
assert.ok(inside.isPastGate('order', 'in_work') && !inside.isPastGate('program', 'in_work') && inside.isPastGate('program', 'review'));
const gatesSent = () => sent().filter(([, body]) => body.ask === 'gate').map(([, body]) => JSON.stringify(body));
sent();
inside.setGate(basket, 'you_finish', 'on', 'project', false);
await settled();
assert.deepEqual(gatesSent(), ['{"ask":"gate","task":"SHOP-14","check":"you_finish","set":"on"}']);
inside.setGate(basket, 'review', 'once', 'project', true);
assert.deepEqual(gatesSent(), [], 'nothing is sent before the Human saw it');
run('state.overlay = null');
inside.setGate(basket, 'review', 'project', 'off', true);
await settled();
assert.deepEqual(gatesSent(), ['{"ask":"gate","task":"SHOP-14","check":"review"}']);
inside.passOnce('SHOP', 'program');
assert.deepEqual(gatesSent(), []);
run('state.overlay = null');

// The level decides which states are skipped, in the words of murmur-proto.
const withChecks = (...on) => inside.wayWords((check) => on.includes(check), false);
assert.equal(withChecks('review', 'you_finish'), 'To do → In work → Review → You finish it → Done. No state is skipped.');
assert.equal(withChecks('careful'), 'To do → In work → Done. Skipped: Review, You finish it. You still finish risky tasks and goals.');
