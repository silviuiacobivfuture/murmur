// Tasks, Plane, different versions and the update notice: what the Human is
// offered, what is sent, and that a key stays nowhere. The daemon is imitated.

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
const answers = { status: () => [200, { now: Date.now(), phone: 'phone', unlocked: run('state.unlocked'), here: false, problems: [], status: run('state.status') }] };
const later = () => new Promise((ok) => { setTimeout(ok, 2); });
const settled = () => quiet(8);
const fetch = async (path, { body }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '');
  const read = body && JSON.parse(body);
  if (!['status', 'inbox', 'history', 'asks/share'].includes(name)) asked.push([name, read]);
  await later();
  const [status, reply] = (answers[name] || (() => [204]))(read);
  return { status, ok: status < 300, headers: { get: () => null }, text: async () => (reply ? JSON.stringify(reply) : '') };
};
const storage = () => ({ kept: [], getItem: () => null, setItem(name, value) { this.kept.push(value); }, removeItem() {} });
const context = vm.createContext({
  Node, URL, console, fetch: counted(fetch), AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout,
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
vm.runInContext(text([...listed('src/assets.rs').slice(0, -1), ...listed('src/inbox.rs'), 'page/settings/parts.js']), context);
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
// What the page asks about an error is not what the Human sends.
const sent = () => asked.splice(0).filter(([name]) => name !== 'explain');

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

// The screens that few people open come later.
assert.match(drawn("lateView(planeScript, 'view')").text, /Opening|not loaded/);
vm.runInContext(`(() => {\n${text(listed('src/extra.rs'))}\n;globalThis.inside = { MAY, actsOf, TASK_ACTS }; })()`, context);
vm.runInContext(`(() => { ${text(listed('src/machines.rs'))} })()`, context);
vm.runInContext(`(() => {\n${text(listed('src/plane.rs'))}\n;Object.assign(globalThis.inside, { readPlane, setup, planePage }); })()`, context);
for (const part of ['flow', 'seek']) vm.runInContext(`(() => {\n${text(listed(`src/${part}.rs`))}\n})()`, context);
const { inside } = context;

// Off until Plane is connected, and then until the room has tasks.
show();
assert.match(drawn('extra.made.list()').text, /Tasks are off/);
press(drawn('extra.made.list()'), 'Connect Plane');
assert.equal(run('state.view'), 'Plane');
assert.ok(!run('Boolean(tasksPart())'), 'Home says nothing about tasks that nobody uses');

// The same rules as in murmur-proto. Each line is an act, a state, who may, and
// the state after it.
if (process.env.TASK_RULES) {
  const known = [];
  for (const line of process.env.TASK_RULES.trim().split('\n')) {
    const [act, state, who] = line.split(' ');
    assert.equal([...(inside.MAY[act][state] || '')].sort().join(''), [...(who || '')].sort().join(''), line);
    known.push(act);
  }
  assert.deepEqual(Object.keys(inside.MAY).filter((act) => !known.includes(act)), []);
}

// What needs the Human is first, then what does not go on.
const plane = { address: 'https://plane.example.com', workspace: 'shop', account: { id: 'u', name: 'murmur' }, you: null, asker: 'desk', keepers: ['desk', 'laptop'], at: 5, unsent: 0, problem: null, connection: ['a1', 'shop'] };
const all = [
  task('S-1', 'to_do'), task('S-2', 'in_work', ['silent'], { worker: web }), task('S-3', 'review', ['needs_finish'], { worker: web, reviewer: api }),
  task('S-4', 'to_do', ['foreign']), task('S-5', 'in_work', [{ mark: 'waits', what: 'the texts' }], { worker: web }), task('S-6', 'in_work', [], { worker: web, sent: false }),
];
show({ plane, tasks: all });
const list = drawn('extra.made.list()');
const order = [...list.text.matchAll(/People can use (S-\d)/g)].map(([, key]) => key);
assert.deepEqual(order, ['S-3', 'S-4', 'S-2', 'S-5', 'S-6', 'S-1']);
assert.match(list.text, /Needs you \(2\).*Does not go on \(2\).*Waits: the texts.*In work \(1\).*To do \(1\)/);
// Never an agent without its machine.
assert.ok(nameOf(find(list, 'People can use S-6, S-6, SHOP, In work, web@laptop')));
run("board.group = 'review'");
assert.match(drawn('extra.made.list()').text, /No such tasks/);
press(drawn('extra.made.list()'), 'Show all');
// A room without tasks, one without projects, and one that is not ready.
const { settings: known } = status;
show({ settings: { ...known, tasks: false }, tasks: [] });
assert.match(drawn('extra.made.list()').text, /Tasks are off in this room.*Open the room/);
show({ settings: { ...known, projects: [] } });
assert.match(drawn('extra.made.list()').text, /No agent has a project yet/);
show({ settings: { ...known, lacks: ['lead'] } });
assert.match(drawn('extra.made.list()').text, /The room is not ready: it needs a lead, which murmur chooses\. The lead gives out no tasks until then\./);
show({ settings: { tasks: true, finisher: 'human', lead_begins: false, approval: null, language: 'en', lacks: [], agents: [{ agent: api, roles: ['reviewer', 'worker'], project: 'SHOP', counts: true }, { agent: web, roles: ['worker', 'reviewer'], project: 'SHOP', counts: true }], projects: [SHOP] } });
assert.match(drawn('extra.made.list()').text, /No open tasks/);
show({ tasks: all });

// The page of a task offers what is possible now, and says who can do the rest.
const full = (key) => ({ ...status.tasks.find((one) => one.key === key), text: 'Why: many ask.', written_by: 'Ann', url: 'https://plane.example.com/shop/browse/S-3', result: 'It works', rounds: 1, steps: [{ at: 1, by: null, part: 'human', state: 'to_do', note: 'In Plane' }, { at: 2, by: api, part: 'lead', state: 'to_do', note: '', what: 'Given to web@laptop' }, { at: 3, by: web, part: 'worker', state: 'review', note: 'Ready' }] });
answers['asks/task'] = (body) => [200, body.ask === 'show' ? { reply: 'task', ...full(body.task) } : { reply: 'done' }];
const page = async (key) => {
  run(`openTask('${key}')`);
  drawn('taskView()');
  await settled();
  sent();
  return drawn('taskView()');
};
const review = await page('S-3');
assert.match(review.text, /Only you can finish it now.*ResultIt works.*many ask.*Plane says that Ann wrote it. That is not proven.*web.*→ Review.*→ Given to web@laptop.*Somebody in Plane.*→ To do/);
assert.match(review.text, /can give it back or say what it waits for/, 'the reviewer cannot finish it in this room');
assert.match(review.text, /Only you finish the tasks of this room/);
assert.match(review.text, /SHOP.*Round 2.*Worker.*web.*Reviewer.*api/);
// What Plane refused hides no text that waits for a yes, neither here nor in the Inbox.
const both = task('S-7', 'to_do', ['foreign', 'rewritten', { mark: 'refused', what: 'It could not be cancelled in Plane.', by: null, yours: true, unmade: false }]);
show({ tasks: [...all, both] });
assert.match((await page('S-7')).text, /Refused by Plane.*Changed after your yes.*Put it away.*Allow/);
context.both = both;
assert.match(drawn("taskCard({ task: both, wish: 'refused' })").text, /It could not be cancelled in Plane\..*It also needs you: Changed after your yes\./);
show({ tasks: all });
await page('S-3');
press(review, 'Finish');
assert.deepEqual(sent(), [['asks/task', { ask: 'act', from: 'user', act: { act: 'accept', task: 'S-3' }, sure: false }]]);
await settled();
press(await page('S-3'), 'Give back');
const sheet = () => drawn('overlayView(state.overlay)');
assert.equal(find(sheet(), 'Give back').onclick, undefined, 'it needs a reason first');
write(sheet(), 'task-missing', ' The mail is missing. ');
answers['asks/task'] = () => [409, { code: 'task.changed', message: 'it changed', why: 'w', fix: 'look again' }];
press(sheet(), 'Give back');
assert.deepEqual(sent()[0][1].act, { act: 'give_back', task: 'S-3', missing: 'The mail is missing.' });
await settled();
// What was typed stays, with what went wrong.
assert.equal(byId(sheet(), 'task-missing').value, ' The mail is missing. ');
assert.match(sheet().text, /it changed.*look again/);
answers['asks/task'] = (body) => [200, { reply: 'task', ...full(body.task || body.act.task) }];
press(sheet(), 'Give back');
await settled();
assert.equal(run('state.overlay'), null);
sent();
// Somebody else wrote it, so nobody gets it before the Human allowed it.
assert.deepEqual(buttons(await page('S-4')).filter((name) => !name.includes('As the project')).slice(0, 4), ['Back', 'Allow', 'Cancel the task', 'More']);
assert.ok(!inside.actsOf(all[3]).includes('give'));
// A yes is for the text on the page, also if the new one cannot be read.
all[3].seen = 'old';
await page('S-4');
const answered = answers['asks/task'];
answers['asks/task'] = ({ ask }) => (ask === 'show' ? [500, { code: 'x', message: 'no', why: 'w', fix: 'f' }] : [200, { reply: 'done' }]);
all[3].seen = 'new';
run("openTasks().find(({ key }) => key === 'S-4').seen = 'new'");
drawn('taskView()');
await settled();
sent();
press(drawn('taskView()'), 'Allow');
assert.deepEqual(sent()[0][1].act, { act: 'allow', task: 'S-4', text: 'old' });
await settled();
sent();
answers['asks/task'] = answered;
// Whoever worked on a task is not offered as its reviewer.
run(`openOverlay(extra.made.sheet('review', ${JSON.stringify(all[5])}))`);
assert.ok(buttons(sheet()).some((name) => name.startsWith('api, api@desk')) && !buttons(sheet()).some((name) => name.includes('web@laptop')));
// A new one: the form says what is missing, and a doubt can be overruled.
run("openOverlay(extra.made.sheet('new', null))");
write(sheet(), 'task-title', 'Too short');
assert.match(find(sheet(), 'Create the task').attributes['data-tip'], /10 to 80 characters/);
write(sheet(), 'task-title', 'Customers can pay by card');
write(sheet(), 'task-why', 'Many ask');
write(sheet(), 'task-done', 'A card works');
answers['asks/task'] = ({ sure }) => (sure ? [200, { reply: 'task', ...full('S-1') }] : [409, { code: 'task.alike', message: 'there are similar tasks: S-1', why: 'w', fix: 'f' }]);
press(sheet(), 'Create the task');
await settled();
press(sheet(), 'Do it anyway');
await settled();
assert.deepEqual(sent().map(([, body]) => [body.act.draft.title, body.act.project, body.sure]), [['Customers can pay by card', 'p1', false], ['Customers can pay by card', 'p1', true]]);
assert.equal(run('state.overlay'), null);

// Who does it: an agent gets it right after, and one message says both. What is refused
// of the second half does not sound as if there was no task.
const fill = () => { for (const [id, text] of [['task-title', 'People can read their bills'], ['task-why', 'Many ask'], ['task-done', 'A bill opens']]) write(sheet(), id, text); };
for (const [fails, said] of [[false, /Created S-1 and gave it to api@desk/], [true, /S-1 is there, but nobody has it yet/]]) {
  answers['asks/task'] = ({ act }) => (fails && act.act === 'give' ? [409, { code: 'task.not_allowed', message: 'not now', why: 'w', fix: 'f' }] : [200, { reply: 'task', ...full('S-1') }]);
  run("openOverlay(extra.made.sheet('new', null)); state.overlay.next = 'api@desk'");
  fill();
  press(sheet(), 'Create the task');
  await settled();
  const [[, { act: made }], [, { act: given }]] = sent();
  assert.deepEqual([made.act, made.later, given.act, given.task, given.to], ['new', false, 'give', 'S-1', { agent: 'api', machine: 'desk' }]);
  assert.match(run('JSON.stringify([notices.done, notices.problems])'), said);
}
// In Later nobody begins it, and a goal has no agent of its own.
run("openOverlay(extra.made.sheet('new', null)); state.overlay.next = 'later'");
fill();
press(sheet(), 'Create the task');
await settled();
assert.deepEqual(sent().map(([, { act }]) => [act.act, act.later]), [['new', true]]);
run("openOverlay(extra.made.sheet('new', null)); state.overlay.plan.goal = true");
assert.ok(!sheet().text.includes('Who does it?'));
run('closeOverlay()');

// Cards in the Inbox, two tasks of one room apart.
const HERE = 'a'.repeat(32);
context.items = [{ room: HERE, room_name: 'home', what: { kind: 'task', task: all[2], wish: 'finish' } }, { room: HERE, room_name: 'home', what: { kind: 'task', task: all[3], wish: 'allow' } }, { room: HERE, room_name: 'home', what: { kind: 'later-kind' } }];
run(`here.id = '${HERE}'; tasksHere(); inbox.items = items`);
assert.equal(run('blocking().length'), 2);
assert.equal(run('new Set(blocking().map(keyOf)).size'), 2);
const cards = drawn("waitingPart(blocking())");
assert.match(cards.text, /Is “People can use S-3” finished\?.*May your agents do “People can use S-4”\?/);
press(cards, 'Allow');
assert.deepEqual(sent()[0][1].act, { act: 'allow', task: 'S-4', text: 'new' });
await settled();

// What Plane refused says so everywhere, until it is put away.
const refused = (yours, more = {}) => ({ mark: 'refused', what: 'It could not be cancelled in Plane, since the project Shop has no state for "Cancelled".', by: yours ? null : web, yours, ...more });
show({ tasks: [task('S-1', 'in_work', [refused(false)], { worker: web }), task('S-7', 'to_do', [refused(true), 'foreign']), task('S-8', 'cancelled', [refused(true, { unmade: true })])] });
const [agents, yours, never] = status.tasks;
assert.match(drawn('extra.made.list()').text, /Needs you \(2\).*S-7.*Refused by Plane.*Does not go on \(1\).*S-1.*Refused by Plane/);
assert.deepEqual([...inside.actsOf(yours)].slice(0, 2), ['put_away', 'allow']);
assert.deepEqual([...inside.actsOf(never)], ['put_away']);
assert.ok(inside.actsOf(agents).includes('put_away') && inside.actsOf(agents)[0] !== 'put_away' && !inside.actsOf(all[0]).includes('put_away'));
assert.match((await page('S-7')).text, /Refused by Plane.*no state for "Cancelled"\. Try it again, or put this away/);
context.items = [{ room: HERE, room_name: 'home', what: { kind: 'task', task: yours, wish: 'refused' } }];
run('inbox.items = items');
const told = drawn('waitingPart(blocking())');
assert.match(told.text, /Plane did not take your change of “People can use S-7”.*no state for "Cancelled"/);
assert.deepEqual(buttons(told).filter((name) => /away|back|Cancel/.test(name)), ['Put it away']);
press(told, 'Put it away');
assert.deepEqual(sent()[0][1].act, { act: 'put_away', task: 'S-7' });
await settled();
show({ tasks: all });

// The address of any page of Plane is enough.
const read = (typed) => JSON.parse(JSON.stringify(inside.readPlane(typed)));
assert.deepEqual(read(' plane.example.com/shop/projects/1/issues '), { address: 'https://plane.example.com', workspace: 'shop' });
assert.deepEqual(read('http://100.64.0.7:8080/shop'), { address: 'http://100.64.0.7:8080', workspace: 'shop' });
for (const typed of ['', 'https://plane.example.com', 'https://plane.example.com/settings/profile', 'javascript:alert(1)', 'https://ann:pw@plane.example.com/shop', 'ftp://plane.example.com/shop']) assert.ok(read(typed).wrong, typed);
assert.equal(inside.planePage('https://api.plane.so', 'shop'), 'https://app.plane.so/shop');

// Connecting: step by step, and the key is gone once it was used or left.
show({ plane: null, tasks: [], pin_set: true });
// Two accounts once one is connected, of which the room uses the first.
const account = (id, name, more) => ({ id, name, address: 'https://plane.example.com', workspace: name, account: { id: 'u', name: 'murmur' }, rooms: [], here: false, machines: ['desk', 'laptop'], problem: null, ...more });
let accounts = [];
const atPlane = (reply) => { answers['asks/plane'] = (body) => (body.ask === 'accounts' ? [200, { reply: 'plane_accounts', accounts }] : reply(body)); };
// What was asked, without what the page looks up by itself.
const wished = () => sent().filter(([, body]) => !body || body.ask !== 'accounts');
atPlane(() => [204]);
run("openView('Plane')");
const guide = () => drawn('planeScript.made.view()');
guide();
await settled();
wished();
const KEY = 'plane_api_made-up';
assert.ok(!/five|own account/i.test(guide().text));
assert.match(find(guide(), 'Go on').attributes['data-tip'], /The address is missing/);
write(guide(), 'plane-address', 'https://plane.example.com/shop');
press(guide(), 'Go on');
const links = guide().all.filter(({ nodeName }) => nodeName === 'a');
assert.deepEqual(links.map(({ attributes }) => attributes.href), ['https://plane.example.com/settings/profile/api-tokens']);
assert.ok(links.every(({ attributes }) => attributes.rel === 'noopener noreferrer'));
// What the key can do is said once, with the other way in one line.
assert.match(guide().text, /The key can do all that its account can, but no agent gets it.*For more separation, make a second account/);
assert.equal(byId(guide(), 'plane-key').attributes.type, 'password');
write(guide(), 'plane-key', KEY);
const check = { reply: 'plane_check', version: '1.4.1', account: { id: 'u', name: 'Ann' }, is_own_account: true, is_admin: false, projects: [{ id: 'p1', key: 'SHOP', name: 'Shop', writes: true, connected: false, started: [], review: null }], people: [{ id: 'u', name: 'Ann' }, { id: 'u2', name: 'Bob' }], findings: [{ code: 'plane.guest', message: 'the account is only a guest in Books', why: 'w', fix: 'make it a member' }] };
atPlane(() => [200, check]);
// With a PIN that is asked for first, and nothing is sent before.
press(guide(), 'Look what it opens');
assert.equal(run('state.overlay.kind'), 'pin');
assert.deepEqual(wished(), []);
run('state.unlocked = true; state.overlay = null');
guide();
await settled();
assert.deepEqual(wished(), [['asks/plane', { ask: 'check', address: 'https://plane.example.com', workspace: 'shop', key: KEY }]]);
assert.match(guide().text, /The key is that of Ann.*The account is only a guest in Books\..*What to do: make it a member\..*Never goes there/);
assert.ok(!JSON.stringify(guide().all.map(({ attributes, data, value }) => [attributes, data, value])).includes(KEY), 'the key is not shown again');
// It is their own account, so nothing is asked: who they are is known.
find(guide(), 'Who are you there: Ann');
atPlane(() => {
  Object.assign(status, { plane });
  accounts = [account('a1', 'shop', { here: true, rooms: ['home'] }), account('a2', 'team', { address: 'https://tasks.example.com' })];
  return [204];
});
press(guide(), 'Connect');
await settled();
assert.deepEqual(wished()[0][1], { ask: 'connect', address: 'https://plane.example.com', workspace: 'shop', key: KEY, you: { id: 'u', name: 'Ann' }, own_account: true, name: null, switch: false });
assert.equal(inside.setup.key, '');
show({ pin_set: false });
guide();
await settled();
const connected = guide();
assert.match(connected.text, /The key is ondesk and laptop.*Projects of this room.*SHOPShop3 open/);
assert.match(connected.text, /Your accounts.*shop.*In this room.*Used in home.*team.*https:\/\/tasks\.example\.com\/team.*No room on this machine uses it/);
// Each account has its own buttons, and the one of the room is not offered again.
assert.ok(!buttons(connected).includes('Use in this room: shop'));
press(connected, 'Use in this room: team');
assert.match(sheet().text, /Use team in this room\?.*Its agents lose their projects.*all tasks stay in Plane/);
press(sheet(), 'Use it');
await settled();
assert.deepEqual(wished()[0], ['asks/plane', { ask: 'use', account: 'a2' }]);
press(guide(), 'Rename: team');
write(sheet(), 'plane-rename', 'No Name');
assert.match(find(sheet(), 'Rename').attributes['data-tip'], /\S/);
write(sheet(), 'plane-rename', 'work');
press(sheet(), 'Rename');
await settled();
assert.deepEqual(wished()[0], ['asks/plane', { ask: 'rename', account: 'a2', name: 'work' }]);
press(guide(), 'Disconnect: shop');
assert.match(sheet().text, /The key is deleted on all your machines.*The agents in home get no more tasks.*all tasks stay in Plane/);
press(sheet(), 'Disconnect');
await settled();
assert.deepEqual(wished()[0], ['asks/plane', { ask: 'disconnect', account: 'a1' }]);

// The projects of the room. One that an agent has cannot be taken away.
atPlane(() => [200, { reply: 'plane_projects', projects: [...check.projects, { ...check.projects[0], id: 'p2', key: 'WEB', name: 'Website' }, { ...check.projects[0], id: 'p3', key: 'BOOK', name: 'Books', writes: false }] }]);
press(guide(), 'Choose the projects');
await settled();
const boxes = () => guide().all.filter(({ nodeName, attributes }) => nodeName === 'input' && attributes.type === 'checkbox');
assert.equal(boxes().length, 3);
boxes()[1].onchange({ target: { checked: true } });
wished();
press(guide(), 'Save');
await settled();
const [chosen] = wished().filter(([, body]) => body && body.change && body.change.change === 'projects');
assert.deepEqual(chosen[1].change.projects.map(({ key }) => key), ['SHOP', 'WEB']);
run('state.overlay = null');

// A machine of the Human was removed, so its key is not safe any more.
accounts[0].problem = { code: 'plane.key_lost', message: 'the key was on studio', why: 'studio is not yours any more', fix: 'make a new key' };
status.plane = { ...plane, keepers: ['desk'], problem: accounts[0].problem };
show();
guide();
await settled();
assert.match(guide().text, /The key was on studio/i);
press(guide(), 'New key: shop');
assert.match(guide().text, /A new key for shop/);
write(guide(), 'plane-key', KEY);
atPlane(() => [200, check]);
press(guide(), 'Look what it opens');
await settled();
wished();
atPlane(() => [204]);
press(guide(), 'Connect');
await settled();
assert.deepEqual(wished()[0][1], { ask: 'connect', address: 'https://plane.example.com', workspace: 'shop', key: KEY, own_account: true, account: 'a1' });
press(guide(), 'Connect another account');
assert.match(guide().text, /Connect another account.*Where is your Plane\?/);
// A second account, or a name that murmur does not know: nobody is guessed.
write(guide(), 'plane-address', 'https://tasks.example.com/home');
press(guide(), 'Go on');
write(guide(), 'plane-key', KEY);
atPlane(() => [200, { ...check, account: { id: 'm', name: 'murmur' }, is_own_account: false, is_admin: true, people: [{ id: 'm', name: 'murmur' }, ...check.people], findings: [] }]);
press(guide(), 'Look what it opens');
await settled();
wished();
assert.match(guide().text, /This account manages the whole workspace, so keep its key as safe as your password\./);
find(guide(), 'Who are you there: Choose');
atPlane(() => [204]);
press(guide(), 'Connect');
await settled();
assert.deepEqual(wished()[0][1], { ask: 'connect', address: 'https://tasks.example.com', workspace: 'home', key: KEY, you: null, own_account: true, name: null, switch: false });
// The accounts are read again.
guide();
await settled();
wished();
press(guide(), 'Connect another account');
press(guide(), 'Back');
guide();
await settled();
press(guide(), 'New key: shop');
write(guide(), 'plane-key', KEY);
run('planeScript.made.leave()');
assert.equal(inside.setup.key, '', 'leaving the page forgets it');
assert.ok(!JSON.stringify([context.localStorage.kept, context.sessionStorage.kept, [...run('pending.values()')]]).includes(KEY));

// The key is not here yet: it comes by itself, or is typed once.
status.plane = { ...plane, connection: null, keepers: [], problem: { code: 'plane.key_away', message: 'no machine has the key', why: 'laptop is off', fix: 'start laptop, or type the key here' } };
accounts = [];
show();
guide();
await settled();
assert.match(guide().text, /The key is not here yet.*start laptop/i);
press(guide(), 'Type the key here');
assert.ok(byId(guide(), 'plane-key'));
run('planeScript.made.leave()');
status.plane = plane;
wished();

// Different versions: one entry, before all others, in every place.
const versions = { target: '0.4.0', later: false, running: false, machines: [
  { machine: 'desk', version: '0.4.0', is_newest: true, online: true, since: 0, waiting: 0, human: null, update: null },
  { machine: 'laptop', version: '0.3.0', is_newest: false, online: true, since: 0, waiting: 3, human: null, update: null },
  { machine: 'studio', version: null, is_newest: false, online: false, since: 5, waiting: 0, human: null, update: null },
  { machine: 'box', version: '0.3.0', is_newest: false, online: true, since: 0, waiting: 0, human: 'Ann', update: null },
] };
const tell = (more = {}) => {
  show({ versions: { ...versions, ...more } });
  context.items = [{ room: HERE, room_name: 'home', what: { kind: 'task', task: all[3], wish: 'allow' } }, { room: HERE, room_name: 'home', what: { kind: 'versions', versions: status.versions } }];
  run('inbox.items = items');
};
show({ tasks: all });
tell();
assert.equal(run('blocking()[0].what.kind'), 'versions');
run("state.view = 'Agents'; notices.problems = []");
assert.match(drawn('topLine()').text, /Different versions: 3 machines need 0\.4\.0/);
const card = drawn('waitingCard(blocking()[0])');
assert.match(card.text, /desk0\.4\.0This machine · OnlineNewest.*laptop0\.3\.0.*3 things wait until laptop has 0\.4\.0.*studio0\.1\.1 or older.*Away for/);
press(card, 'Update all to 0.4.0');
press(card, 'Not now');
assert.deepEqual(sent(), [['update', { machines: [] }], ['asks/updates', { ask: 'answer', version: '0.4.0', answer: 'later' }]]);
await settled();
assert.ok(!find(card, 'Ask Ann to update box').attributes['aria-disabled']);
tell({ later: true });
assert.equal(run('blocking().length'), 1, 'it does not wait for the Human any more');
assert.match(drawn('updatesPart()').text, /Different versions/);
press(drawn('updatesPart()'), 'Different versions: 3 machines need 0.4.0');
assert.match(drawn('updatesPart()').text, /Update all to 0\.4\.0/);
tell({ running: true, machines: [versions.machines[0], { ...versions.machines[1], update: 'running' }, versions.machines[2]] });
assert.match(drawn('runningPart()').text, /laptop.*Updating.*Its agents keep running.*studio.*When it is back/);
// A message that waits because of it says so, and one between equals does not.
assert.equal(run("look('delivery', deliveryOf({ state: 'queued', to: 'web@laptop' })).word"), 'Waits until laptop has 0.4.0');
assert.equal(run("deliveryOf({ state: 'delivered', to: 'web@laptop' })"), 'delivered');
assert.equal(run("deliveryOf({ state: 'queued', to: 'api@desk' })"), 'queued');

// A new version asks once, for all machines, and can be put off or skipped.
show({ versions: null });
context.items = [{ room: HERE, room_name: 'home', what: { kind: 'update', notice: { release: { version: '0.4.1', notes: 'Faster.' }, machines: ['desk', 'laptop'], answer: null } } }];
run('inbox.items = items');
assert.equal(run('blocking().length'), 0);
const notice = drawn('updatesPart()');
assert.match(notice.text, /murmur 0\.4\.1 is there.*For desk, laptop.*Faster\./);
press(notice, 'Install everywhere');
press(notice, 'Skip this version');
assert.deepEqual(sent(), [['update', { machines: [] }], ['asks/updates', { ask: 'answer', version: '0.4.1', answer: 'skip' }]]);
await settled();
const settings = drawn('machinesScript.made.machinesView()');
const [off] = settings.all.filter(({ nodeName, text: name }) => nodeName === 'button' && name === 'Off');
off.onclick();
assert.deepEqual(sent(), [['asks/updates', { ask: 'look', enabled: false }]]);

// Everything that can be pressed or written in has a name.
show({ plane, tasks: all });
for (const code of ['extra.made.list()', 'tasksPart()', 'planeScript.made.view()', "extra.made.task('S-3')", 'planeSettings()']) {
  for (const node of drawn(code).all.filter(({ nodeName }) => ['button', 'input', 'textarea', 'a'].includes(nodeName))) assert.ok(nameOf(node).trim(), code);
}

// Every act that the page offers, in every state, as it sends it. The daemon gets
// the same lines in its own tests, see `page.rs` there. After a change on purpose:
// `UPDATE=1 node tests/tasks.mjs`.
const [worker, reviewer] = [{ agent: 'api', machine: 'beta' }, { agent: 'eye', machine: 'beta' }];
const working = [{ agent: worker, roles: ['worker'], project: 'SHOP', counts: true }, { agent: reviewer, roles: ['reviewer'], project: 'SHOP', counts: true }];
show({ plane, tasks: [], settings: { ...known, finisher: 'reviewer', agents: working } });
await settled();
sent();
// The list may ask for what it shows, so only the acts count here.
const acts = () => sent().filter(([, body]) => body && body.act);
// What agents propose is above the tasks, and the Human can answer for the lead.
const proposal = { key: '1a2b3c4d', by: web, project: 'SHOP', title: 'Customers can pay by card', text: 'Why: many give up.', at: 5 };
show({ proposals: [proposal, { ...proposal, key: '2b3c4d5e', about: 'S-1', title: 'Another text' }] });
run("Object.assign(tasksHere(), { project: '', group: '' })");
answers['asks/task'] = () => [200, { reply: 'done' }];
let proposed = drawn('extra.made.list()');
assert.match(proposed.text, /Proposed by agents \(2\).*pay by card.*web.*laptop.*a new task.*waits for the lead.*another text for S-1/);
press(proposed, 'Add it as a task');
await settled();
assert.deepEqual(acts().map(([path, body]) => [path, body.act]), [['asks/task', { act: 'judge', proposal: '1a2b3c4d', verdict: 'added', note: '' }]]);
press(drawn('extra.made.list()'), 'Refuse');
proposed = drawn('extra.made.list()');
assert.ok(!find(proposed, 'Refuse it').onclick, 'a refusal needs a reason');
write(proposed, 'proposal-1a2b3c4d', 'We have it already.');
press(drawn('extra.made.list()'), 'Refuse it');
await settled();
assert.deepEqual(sent().map(([, body]) => body.act), [{ act: 'judge', proposal: '1a2b3c4d', verdict: 'refused', note: 'We have it already.' }]);
assert.ok(find(drawn('extra.made.list()'), 'Join it with a task that is there'), 'one that is there already can take it');
// A note can go with each answer, and those that have one stand with the closed tasks.
sent();
press(drawn('extra.made.list()'), 'Add a note');
write(drawn('extra.made.list()'), 'proposal-1a2b3c4d', 'Good idea.');
press(drawn('extra.made.list()'), 'Add it as a task');
await settled();
assert.deepEqual(acts().map(([, body]) => body.act.note), ['Good idea.']);
show({ proposals: [] });
run("Object.assign(tasksHere(), { group: 'closed', closed: { tasks: [], failure: null, proposals: [{ key: 'p', title: 'Pay later', text: '', at: 5, answer: { verdict: 'joined', task: 'S-1', note: 'The same', at: 6 } }] } })");
assert.match(drawn('extra.made.list()').text, /Proposals with an answer \(1\).*Pay later.*It was joined with S-1.*The same/);
run("Object.assign(tasksHere(), { group: '', closed: null })");
assert.doesNotMatch(drawn('extra.made.list()').text, /Proposed by agents/);

const offered = [];
for (const [how, foreign, has] of [
  ['later', false, false], ['later', true, false], ['to_do', false, false], ['to_do', true, false], ['to_do', false, true],
  ['in_work', false, true], ['review', false, true], ['done', false, false], ['cancelled', false, false],
]) {
  context.one = task('SHOP-1', how, foreign ? ['foreign'] : [], { worker: has ? worker : null });
  for (const act of run('inside.actsOf(one)')) {
    answers['asks/task'] = () => [200, { reply: 'task', ...context.one }];
    const [, , , field] = inside.TASK_ACTS[act];
    if (field || act === 'review') {
      run(`openOverlay(extra.made.sheet('${act}', one))`);
      if (field) write(sheet(), `task-${field}`, 'Ann wants it so.');
      if (act === 'finish') {
        assert.ok(!find(sheet(), 'Send to review').onclick, 'it also needs how it was checked');
        write(sheet(), 'task-checked', 'I tried it with a test card.');
      }
      if (['give', 'review'].includes(act)) sheet().all.find((node) => node.nodeName === 'button' && /@beta/.test(nameOf(node))).onclick();
      sheet();
      run('state.overlay.submit(true)');
    } else run(`doTask('${act}', one, undefined, 'Done')`);
    await settled();
    const [[path, body] = [], ...others] = sent();
    assert.equal(path, 'asks/task', act);
    assert.deepEqual(others, []);
    assert.equal(run('state.overlay'), null, `${act} in ${how} was not accepted`);
    offered.push(JSON.stringify({ state: how, foreign, worker: has, act, body }));
  }
}
const ACTS = 'tests/common/task_acts.txt';
if (process.env.UPDATE) fs.writeFileSync(ACTS, `${offered.join('\n')}\n`);
assert.deepEqual(offered, fs.readFileSync(ACTS, 'utf8').trim().split('\n'));
process.exit(0);
