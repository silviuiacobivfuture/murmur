// Rooms, teams, changes that wait and names, as the page shows and asks for
// them. The server is imitated: it notes what is asked and gives what is set.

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
  cloneNode() { return this; }
  remove() {}
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join(' '); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const HOME = 'a'.repeat(32);
const OFFICE = 'b'.repeat(32);
const id = (sequence) => ({ author: [1], sequence });
const failure = (code) => [409, { code, message: `it says ${code}`, why: 'w', fix: 'f' }];

const agents = (...names) => names.map((name) => ({ name, title: name, status: 'idle', folder: `/${name}`, activity: '', since: 1, policy: { policy: 'ask', source: 'default' } }));
const status = {
  version: '0.4.0', room: 'home', pin_set: true, transfers: [], phones: [], questions: [], approvals: [], changes: [], removed_talks: [], humans: [], invitations: [], popups: 'simple',
  lead: { agent: 'api', machine: 'desk' },
  machines: [
    { id: [1], name: 'desk', online: true, is_this: true, facts: null, round_trip_micros: null, queued: 0, agents: agents('api', 'docs') },
    { id: [2], name: 'laptop', online: false, facts: { version: '0.3.1' }, round_trip_micros: null, queued: 0, agents: agents('web') },
  ],
  rooms: [
    { id: HOME, name: 'home', owner: 'dan', is_own: true, is_shown: true, has_page: true, machines: 2, online: 1, waiting: 0, agents: ['api'], pin_set: true },
    { id: OFFICE, name: 'office', owner: 'ann', is_own: false, is_shown: false, has_page: false, machines: 3, online: 3, waiting: 2, agents: [], pin_set: false },
  ],
  teams: [{
    name: 'shop', members: [{ agent: 'api', machine: 'desk' }, { agent: 'web', machine: 'laptop' }],
    settings: {
      purpose: { text: 'Sell coffee', by: 'human', machine: 'desk', at: 5, before: null }, done: { text: 'It works', by: { agent: 'api' }, machine: 'desk', at: 5, before: 'It runs' },
      rules: { text: '', by: null, machine: null, at: 0, before: null }, language: 'en', approval: 'ask', tasks: false, projects: [], finisher: 'reviewer', lead_begins: false,
      members: [{ agent: { agent: 'api', machine: 'desk' }, roles: ['worker'], approval: null, counts: true }, { agent: { agent: 'web', machine: 'laptop' }, roles: [], approval: 'auto', counts: false }],
    },
  }],
};
const asked = [];
const answers = {
  status: () => [200, { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status }],
  history: () => [200, []], inbox: () => [200, { items: [], more: false }], storage: () => [200, null], nets: () => [200, null],
  'asks/team': ({ ask }) => (ask === 'templates' ? [200, { templates: [{ template: { name: 'build', about: 'Makes things', roles: [{ role: 'worker', count: 2 }] }, built_in: true }] }] : [204]),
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
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n');
const run = (code) => vm.runInContext(code, context);
run(listed('src/assets.rs'));
// From here on, only what is on every screen is there.
context.document.getElementById = (name) => (['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
// A module: its names are its own.
run(`(() => { ${listed('src/more.rs')} })()`);
run("state.phase = 'ready'; state.connection = 'online'");
const show = (more = {}) => {
  context.more_status = { ...status, ...more };
  run('applyStatus({ now: Date.now(), phone: null, unlocked: true, here: false, problems: [], status: more_status }); state.phase = "ready"; state.connection = "online"');
};
const draw = (code) => run(`h('div', null, ${code})`);
const has = (view, ...texts) => { for (const text of texts) assert.ok(view.text.includes(text), `${text} in ${view.text}`); };
const hasNot = (view, ...texts) => { for (const text of texts) assert.ok(!view.text.includes(text), `no ${text} in ${view.text}`); };
// With a space at its end, a label is the whole one.
const buttonIn = (view, label) => view.find((node) => node.attributes.type === 'button' && (label.endsWith(' ') ? node.text.trim() === label.trim() : node.text.includes(label)))[0];
const press = (view, label) => {
  const found = buttonIn(view, label);
  assert.ok(found && found.onclick, `${label} in ${view.text}`);
  found.onclick();
};
const settled = async () => { for (let i = 0; i < 15; i += 1) await later(); };
const overlay = () => draw('overlayView(state.overlay)');
const last = (name) => asked.filter(([path]) => path === name).at(-1)?.[1];
const plain = (value) => JSON.parse(JSON.stringify(value));
show();
await settled();

// All rooms, with whose they are and whether they have a PIN.
run("openView('Rooms')");
let view = draw('currentView()');
has(view, 'home', 'yours', 'office', 'of ann, not yours', '2 waiting', 'No PIN', 'New room', 'Join a room');

// Without a PIN rooms are only managed on the machine itself, and it says so.
show({ pin_set: false, rooms: status.rooms.map((room) => ({ ...room, pin_set: false })) });
view = draw('currentView()');
assert.equal(buttonIn(view, 'New room').attributes['aria-disabled'], 'true');
has(view, 'Only on desk itself, as long as home has no PIN');
run('state.isHere = true');
assert.equal(buttonIn(draw('currentView()'), 'New room').attributes['aria-disabled'], undefined);
show();

// Creating asks for the password twice, says where it happens, and forgets it.
press(draw('currentView()'), 'New room');
view = overlay();
has(view, 'Name of the room', 'This is done on desk');
assert.equal(buttonIn(view, 'Create').attributes['aria-disabled'], 'true');
run("Object.assign(state.overlay, { name: 'Work', password: 'long enough 1', repeated: 'long enough 1' })");
has(overlay(), '"W" cannot be in a name', 'Use work');
run("state.overlay.name = 'office'");
has(overlay(), 'Another room is already called office', 'Use office-2');
run("state.overlay.name = 'work'; state.overlay.password = 'short'");
has(overlay(), 'At least 10 characters');
run("state.overlay.password = 'long enough 1'");
answers.create = () => failure('room.name_taken');
press(overlay(), 'Create');
assert.deepEqual(last('create'), { name: 'work', machine: 'desk', password: 'long enough 1' });
assert.ok(!JSON.stringify(plain(run('({ ...state.overlay, sent: null })'))).includes('long enough'));
await settled();
// What failed is said where it was typed, and what is no secret stays there.
has(overlay(), 'it says room.name_taken');
assert.equal(run('state.overlay.name'), 'work');

// Which Claudes take part: the one that leads is added first.
answers['asks/arrange'] = () => [200, { claudes: [
  { claude_session: 's1', title: 'Shop', folder: '/work/shop', is_open: true },
  { claude_session: 's2', title: 'x', folder: '/work/web', is_open: false, agent: { name: 'web', room: 'old', leads: true } },
] }];
{
  const { lead } = status;
  show({ lead: null });
  run('openOverlay(lazy.made.membersEdit())');
  overlay();
  await settled();
  has(overlay(), 'Shop', '/work/shop', 'web', 'leaves old, which is then without a lead', 'not open now');
  assert.equal(buttonIn(overlay(), 'Add').attributes['aria-disabled'], 'true');
  run("state.overlay.taken.add('s1').add('s2')");
  has(overlay(), 'Add 2 agents');
  assert.equal(buttonIn(overlay(), 'Add 2 agents').attributes['aria-disabled'], 'true');
  press(overlay(), 'Let web lead');
  const added = [];
  answers.claude = (body) => { added.push(body); return [204, null]; };
  press(overlay(), 'Add 2 agents');
  await settled();
  await settled();
  assert.deepEqual(plain(added.map((one) => one && [one.claude_session, one.switch])), [['s2', true], ['s1', false]]);
  show({ lead });
}

// Joining: a room that was found, or an address with or without its port.
answers.find = () => [200, { rooms: [{ id: Array(16).fill(9), name: 'workshop', machine: 'attic', address: '100.64.0.9:47800' }], silent: [] }];
run("openOverlay(lazy.made.roomEdit('join'))");
await settled();
has(overlay(), 'workshop', 'on attic');
run("state.overlay.password = 'the password'");
answers.join = () => failure('pair.rejected');
press(overlay(), 'Join');
assert.deepEqual([last('join').through, last('join').room], ['100.64.0.9:47800', Array(16).fill(9)]);
await settled();
for (const [typed, through] of [['100.64.0.7', '100.64.0.7:47800'], ['100.64.0.7:5000', '100.64.0.7:5000'], ['fd7a::1', '[fd7a::1]:47800'], ['[fd7a::1]:5000', '[fd7a::1]:5000']]) {
  run(`Object.assign(state.overlay, { address: '${typed}', password: 'p' })`);
  overlay();
  run('state.overlay.submit()');
  assert.deepEqual([last('join').through, last('join').room], [through, null]);
  await settled();
}
run("Object.assign(state.overlay, { address: 'desk', password: 'p' })");
has(overlay(), 'This is no address');

// The page of a room has all that belongs to it.
run('closeOverlay(); openRoom()');
view = draw('currentView()');
has(view, 'Who is in it', 'Password and PIN', 'Networks', 'Lead', 'Storage', 'Leave this room', 'show the old name until they are updated');
run("startEdit('room-name', 'barn')");
press(draw('currentView()'), 'Save');
assert.deepEqual(last('asks/arrange'), { ask: 'rename_room', name: 'barn' });
await settled();

// Leaving needs the name only if everything is lost with it.
view = draw("askView(lazy.made.leaving())");
has(view, 'What is deleted on desk', 'the other machines keep the room');
hasNot(view, 'Type home');
show({ machines: status.machines.slice(0, 1) });
run('openOverlay(lazy.made.leaving())');
has(overlay(), 'all of it is lost', 'Type home');
assert.equal(buttonIn(overlay(), 'Leave the room').attributes['aria-disabled'], 'true');
run("state.overlay.entered = 'home'");
press(overlay(), 'Leave the room');
assert.deepEqual(last('leave'), { name: 'home' });
await settled();
assert.equal(run('notices.problems.length'), 0);
run('Object.assign(notices, { problems: [] })');
show();

// A team: who wrote each text, and what was there before.
run("openTeam('shop')");
await settled();
view = draw('currentView()');
has(view, 'Sell coffee', 'Written by you', 'Written by api@desk', 'Waits for your yes', 'Tasks come from Plane');
press(view, 'Put back');
assert.deepEqual(last('asks/team'), { ask: 'change', from: 'user', team: 'shop', patch: { done: 'It runs' }, why: '' });
press(draw('currentView()'), 'reviewer');
assert.deepEqual(last('asks/team').patch, { roles: [{ agent: { agent: 'api', machine: 'desk' }, roles: ['worker', 'reviewer'] }] });
await settled();

// More freedom: first what would pass, then the yes for exactly that.
const change = { change: 'approval', of: { team: 'shop' }, policy: 'auto' };
const flow = { from: [{ agent: 'api', machine: 'desk' }], to: { agent: 'web', machine: 'laptop' }, before: 'ask', after: 'auto' };
const outcome = { flows: [flow], members: [], loosens: true, notes: ['laptop has murmur 0.3'], guarded: true, seen: 's1' };
const waiting = { id: id(7), by: 'human', machine: 'desk', at: 5, why: '', change, outcome, blocked: null };
answers['asks/change'] = ({ ask }) => ({ preview: [200, outcome], ask: [200, { reply: 'change_waits', change: waiting }], answer: [204] }[ask]);
context.change = change;
await run('propose(change)');
view = overlay();
has(view, 'Approvals in @shop', 'Ask', 'Auto', 'From then on, without asking you', 'the lead → web on laptop', 'laptop has murmur 0.3', 'everybody outside @shop');
press(view, 'Yes, change it');
await settled();
assert.deepEqual(asked.filter(([path]) => path === 'asks/change').map(([, body]) => [body.ask, body.seen]), [['preview', undefined], ['ask', undefined], ['answer', 's1']]);
// Something else than what was shown gets no yes by itself.
answers['asks/change'] = ({ ask }) => ({ preview: [200, outcome], ask: [200, { reply: 'change_waits', change: { ...waiting, outcome: { ...outcome, seen: 's2' } } }] }[ask]);
await run('propose(change)');
press(overlay(), 'Yes, change it');
await settled();
has(overlay(), 'Something changed since you looked');
assert.equal(last('asks/change').ask, 'ask');
run('closeOverlay()');

// Without a PIN nobody can allow it, but a no needs none.
show({ pin_set: false });
context.info = { ...waiting, id: id(8), by: { agent: 'web' }, machine: 'laptop', why: 'We ask you often' };
run('openChange(info)');
view = overlay();
has(view, 'web on laptop asks for a change', 'We ask you often', 'An agent could have written this reason', 'Set a PIN');
assert.equal(buttonIn(view, 'Yes, change it').attributes['aria-disabled'], 'true');
answers['asks/change'] = () => [204];
press(view, 'No ');
await settled();
assert.deepEqual([last('asks/change').allow, last('asks/change').seen], [false, '']);
show();

// A setting that needs a PIN first: why, setting one there, and then it happens.
show({ pin_set: false });
let isSet = false;
answers.policy = () => (isSet ? [204] : failure('change.needs_pin'));
answers.pin = () => { isSet = true; return [204]; };
const policy = "act({ kind: 'policy', path: 'policy', body: { scope: { machine: 'desk' }, policy: 'auto' }, change: { change: 'policy', machine: '01', agent: null, policy: 'auto', whose: 'desk' } })";
await run(policy);
has(overlay(), 'This needs a PIN first', 'any program that runs on your machines');
const times = () => asked.filter(([path]) => path === 'policy').length;
assert.equal(times(), 1);
run("Object.assign(state.overlay, { password: 'p', fresh: '1234', repeated: '1234' })");
press(overlay(), 'Set PIN and go on');
await settled();
assert.deepEqual([times(), run('state.overlay'), run('notices.problems.length')], [2, null, 0]);
// Who sets none is told that nothing happened, and the same with a PIN that is asked for.
isSet = false;
await run(policy);
run('closeOverlay()');
has(draw('problems()'), 'no PIN was set');
run('notices.problems = []');
answers.policy = () => failure('control.locked');
show();
await run(policy);
has(overlay(), 'Enter your PIN');
run('closeOverlay(); notices.problems = []');
show();
await settled();

// The card at Home, also for one that this version cannot read.
answers.inbox = () => [200, { items: [{ room: HOME, room_name: 'home', what: { kind: 'change', change: { ...context.info, id: id(9) } } }], more: false }];
// It is loaded again by itself when another load was still under way.
run('loadInbox()');
for (let i = 0; i < 1000 && !run('waitingItems().length'); i += 1) await later();
run("openView('Home')");
view = draw('currentView()');
has(view, 'web on laptop', 'asks for a change', 'See what it does');
assert.equal(run("waitingIn('Home')"), 1);
context.unknown = { ...context.info, change: null, outcome: null };
has(draw('changeCard(unknown)'), 'cannot show it');
run('openChange(unknown)');
assert.equal(buttonIn(overlay(), 'Yes, change it').attributes['aria-disabled'], 'true');
assert.ok(buttonIn(overlay(), 'No ').onclick);
// If the outcome is another one by now, that is shown instead of an error.
run('openChange(info)');
answers['asks/change'] = () => failure('change.outdated');
answers.inbox = () => [200, { items: [{ room: HOME, room_name: 'home', what: { kind: 'change', change: { ...context.info, outcome: { ...outcome, seen: 's3' } } } }], more: false }];
press(overlay(), 'Yes, change it');
await settled();
for (let i = 0; i < 1000 && !run('state.overlay'); i += 1) await later();
has(overlay(), 'Something changed since you looked');
press(overlay(), 'Yes, change it');
assert.equal(last('asks/change').seen, 's3');
await settled();
run('state.overlay = null; notices.problems = []');
// Each kind of change is described.
const agent = { agent: 'api', machine: 'desk' };
for (const one of [{ change: 'lead', agent }, { change: 'start_lead', machine: 'desk', folder: null }, { change: 'member', team: 'shop', agent, member: true }, { change: 'team', team: 'shop', patch: { deleted: true } },
  { change: 'team', team: 'shop', patch: { name: 'store' } }, { change: 'tasks', team: 'shop', on: true }, { change: 'project', team: 'shop', project: 'p', key: 'SHOP', on: true, review: null }, { change: 'finisher', team: 'shop', finisher: 'human' },
  { change: 'lead_begins', team: 'shop', allowed: true }, { change: 'plane', address: 'https://plane.example.com', workspace: 'w' }, { change: 'you', person: null }, { change: 'move_agent', agent, room: OFFICE },
  { change: 'plane_key', machine: 'laptop' }, { change: 'rename_room', name: 'barn' }, { change: 'leave', machine: 'desk' }, { change: 'approval', of: { machine: 'desk' }, policy: 'auto' }, { change: 'approval', of: { agent }, policy: null },
  { change: 'approval', of: { member: { team: 'shop', agent } }, policy: null }, { change: 'later' }]) {
  context.one = one;
  for (const room of [HOME, OFFICE]) {
    const facts = run(`changeFacts(one, '${room}')`);
    assert.ok(facts.what && facts.after && !/undefined|null|\[object/.test(JSON.stringify(Object.values(plain(facts)).filter((text) => typeof text === 'string'))), JSON.stringify(facts));
  }
}
assert.match(run("changeFacts({ change: 'plane_key', machine: 'laptop' })").means, /^laptop can then do in Plane/);

// Renaming an agent follows the rules for names, and keeps what was typed.
run("openOverlay(renameAgent(machines()[0], 'docs')); state.overlay.name = 'lead'");
has(overlay(), 'Only the lead of a room can be called lead');
run("state.overlay.name = 'api'");
has(overlay(), 'Another agent is already called api', 'Use api-2');
run("state.overlay.name = 'texts'");
press(overlay(), 'Rename ');
assert.deepEqual(last('asks/arrange'), { ask: 'rename_agent', agent: { agent: 'docs', machine: 'desk' }, name: 'texts' });
await settled();
run("openOverlay(renameAgent(machines()[1], 'web'))");
has(overlay(), 'It is renamed when laptop is back');
press(overlay(), "Use the Claude's name");
assert.equal(last('asks/arrange').name, null);
await settled();

// A conversation is taken away with a way back, and comes back with a message.
await run("removeTalk('docs@desk')");
assert.deepEqual(last('asks/arrange'), { ask: 'remove_conversation', with: 'docs@desk', undo: false });
view = draw('undoLine()');
has(view, 'Removed the conversation with docs on desk');
press(view, 'Undo');
assert.equal(last('asks/arrange').undo, true);
await settled();
show({ removed_talks: [{ with: 'docs@desk', at: { millis: 50, counter: 0 } }] });
assert.equal(run("conversationLines().includes('docs@desk')"), false);
run("sorted.byName.set('docs@desk', [{ item: { timestamp: { millis: 51, counter: 0 } } }]); sorted.threads.push({ who: 'docs@desk' })");
assert.equal(run("conversationLines().includes('docs@desk')"), true);

// Why a message waits, in one sentence.
context.item = { id: id(20), machine: 'desk', timestamp: { millis: 5, counter: 0 }, event: { message: { from: { agent: 'api' }, to: { agent: 'web', machine: 'laptop' }, machine: [2], team: null, text: 'x', attachments: [], reply_to: null, hops: 0 } } };
answers['asks/team'] = () => [200, { policy: 'ask', because: { line: 'member', team: 'shop' } }];
press(draw('whyItWaits(item, here.id)'), 'Why does it wait?');
await settled();
assert.deepEqual(last('asks/team'), { ask: 'why', from: { agent: 'api', machine: 'desk' }, to: { agent: 'web', machine: 'laptop' } });
has(draw('whyItWaits(item, here.id)'), 'web is set to Ask in @shop.', 'Change that');

// Without Plane a team leads there, and with it the team chooses its project.
run("closeOverlay(); openTeam('shop')");
press(draw('currentView()'), 'Connect Plane');
assert.equal(run('state.view'), 'Plane');
const plane = { address: 'https://plane.example.com/shop', keepers: ['desk'], unsent: 0, problem: null, at: 5 };
answers['asks/plane'] = () => [200, { projects: [{ id: 'p1', key: 'SHOP', name: 'Shop', open: 2, writes: true, connected: false, review: 'Review' }] }];
show({ plane });
run("openTeam('shop')");
has(draw('currentView()'), 'Work on tasks', 'Add project', 'Rules');
hasNot(draw('currentView()'), 'Connect Plane');

// What waits is in one order, whatever it is about: different versions hold up
// the rest, and a permission ends by itself.
const since = (kind, more) => ({ room: HOME, room_name: 'home', since: 5, what: { kind, ...more } });
const asks = { ...waiting, id: id(40), by: { agent: 'api' } };
const task = { key: 'SHOP-9', title: 'Customers can pay with their card', team: 'shop', state: 'review', since: 5, marks: [{ mark: 'needs_finish' }], worker: null, reviewer: null };
const permission = { id: id(41), machine: 'desk', timestamp: { millis: 5, counter: 0 }, event: { dialog: { from: 'api', ask: { permission: { tool: 'Bash', detail: 'echo hello', is_cut: false } } } } };
const versions = { target: '0.4.1', later: false, running: false, machines: [{ machine: 'laptop', version: '0.4.0', is_newest: false, online: true, since: 0, waiting: 0, human: null, update: null }] };
const items = [since('change', { change: asks }), since('task', { task, wish: 'finish' }), since('dialog', { item: permission }), since('versions', { versions })];
answers.inbox = () => [200, { items, more: false }];
const all = { plane, versions, tasks: [task], changes: [asks], dialogs: [permission] };
answers.status = () => [200, { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status: { ...status, ...all } }];
show(all);
await run('loadInbox()');
await settled();
assert.deepEqual(plain(run('blocking().map(({ what }) => what.kind)')), ['versions', 'dialog', 'change', 'task']);
run("openView('Home')");
has(draw('currentView()'), 'asks for a change', 'Customers can pay with their card', 'echo hello', '0.4.1');
