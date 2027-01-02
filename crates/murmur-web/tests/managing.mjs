// Rooms and what is set in them, changes that wait and names, as the page shows and asks for
// them. The server is imitated: it notes what is asked and gives what is set.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { counted, quiet } from './quiet.mjs';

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
const HOME = 'a'.repeat(32);
const OFFICE = 'b'.repeat(32);
const id = (sequence) => ({ author: [1], sequence });
const failure = (code) => [409, { code, message: `it says ${code}`, why: 'w', fix: 'f' }];

const agents = (...names) => names.map((name) => ({ name, title: name, status: 'idle', folder: `/${name}`, activity: '', since: 1, policy: { policy: 'ask', source: 'default' } }));
const status = {
  version: '0.4.0', room: 'home', pin_set: true, transfers: [], phones: [], questions: [], approvals: [], changes: [], removed_talks: [], humans: [], invitations: [], popups: 'simple',
  lead: { agent: 'api', machine: 'desk' }, roles: { order: [], leading: { state: 'here' } },
  machines: [
    { id: [1], name: 'desk', online: true, is_this: true, facts: null, round_trip_micros: null, queued: 0, agents: agents('api', 'docs') },
    { id: [2], name: 'laptop', online: false, facts: { version: '0.3.1' }, round_trip_micros: null, queued: 0, agents: agents('web') },
  ],
  rooms: [
    { id: HOME, name: 'home', owner: 'dan', is_own: true, is_ready: false, is_shown: true, has_page: true, machines: 2, online: 1, waiting: 0, agents: ['api'], pin_set: true },
    { id: OFFICE, name: 'office', owner: 'ann', is_own: false, is_shown: false, has_page: false, machines: 3, online: 3, waiting: 2, agents: [], pin_set: false },
  ],
  settings: {
    purpose: { text: 'Sell coffee', by: 'human', machine: 'desk', at: 5, before: null }, done: { text: 'It works', by: { agent: 'api' }, machine: 'desk', at: 5, before: 'It runs' },
    rules: { text: '', by: null, machine: null, at: 0, before: null }, language: 'en', approval: 'ask', tasks: false, projects: [], finisher: 'reviewer', lead_begins: false,
    agents: [{ agent: { agent: 'api', machine: 'desk' }, roles: ['worker'], project: null, counts: true }, { agent: { agent: 'web', machine: 'laptop' }, roles: [], project: null, counts: false }], lacks: ['worker'],
  },
};
const defaults = { password: false, pin: false };
const asked = [];
const answers = {
  status: () => [200, { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status }],
  history: () => [200, []], inbox: () => [200, { items: [], more: false }], storage: () => [200, null], nets: () => [200, null],
  'asks/defaults': ({ ask }) => (ask === 'show' ? [200, { reply: 'defaults', password: defaults.password, pin: defaults.pin }] : [204]),
  'asks/room': ({ ask }) => (ask === 'templates' ? [200, { templates: [{ template: { name: 'build', about: 'Makes things', roles: [{ role: 'worker', count: 2 }] }, built_in: true }, { template: { murmur_template: 1, name: 'coffee', about: 'Like shop', purpose: '', done: '', rules: 'Be kind', roles: [], wishes: { tasks: false }, by_human: true }, built_in: false }] }] : [204]),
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
  Node, URL, TextEncoder, console, fetch: counted(fetch), AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout,
  document: {
    hidden: false, createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: () => new Node(), addEventListener() {},
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(), querySelector: () => ({}), activeElement: { nodeName: 'BODY' },
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', href: 'https://desk.example/', pathname: '/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
// Nobody waits until a notice or the address of a download ends.
context.setTimeout = (then, millis) => millis < 1000 && setTimeout(then, millis);
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n');
const run = (code) => vm.runInContext(code, context);
run(listed('src/assets.rs'));
// From here on, only what is on every screen is there.
context.document.getElementById = (name) => (['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
// Modules: their names are their own.
for (const file of ['inbox', 'more', 'inside', 'machines', 'chat', 'agents', 'share']) run(`(() => { ${listed(`src/${file}.rs`)} })()`);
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
const byId = (view, name) => view.find((node) => node.attributes.id === name)[0];
const settled = () => quiet(15);
const overlay = () => draw('overlayView(state.overlay)');
const last = (name) => asked.filter(([path]) => path === name).at(-1)?.[1];
const plain = (value) => JSON.parse(JSON.stringify(value));
show();
await settled();

// All rooms, with whose they are and whether they have a PIN.
run("openView('Rooms')");
let view = draw('currentView()');
has(view, 'home', 'yours', 'office', 'of ann, not yours', '2 waiting', 'Not ready', 'No PIN', 'New room', 'Join a room');

// Without a PIN rooms are only managed on the machine itself, and it says so.
show({ pin_set: false, rooms: status.rooms.map((room) => ({ ...room, pin_set: false })) });
view = draw('currentView()');
assert.equal(buttonIn(view, 'New room').attributes['aria-disabled'], 'true');
has(view, 'Only on desk itself, as long as home has no PIN');
// The PIN can be set on the page of the room.
run('openRoom()');
view = draw('currentView()');
has(view, 'No PIN', 'Without a PIN, an agent that runs commands');
hasNot(view, 'Change the password');
assert.equal(buttonIn(view, 'Set a PIN').attributes['aria-disabled'], undefined);
run("openView('Rooms')");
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
assert.deepEqual(last('create'), { name: 'work', machine: 'desk', password: 'long enough 1', pin: 'none' });
assert.ok(!JSON.stringify(plain(run('({ ...state.overlay, sent: null })'))).includes('long enough'));
await settled();
// What failed is said where it was typed, and what is no secret stays there.
has(overlay(), 'it says room.name_taken');
assert.equal(run('state.overlay.name'), 'work');

// Without defaults it says so, and a PIN can be typed for it.
has(overlay(), 'No default PIN is set. You can set one in the settings.', 'Without one, nothing can pass without asking you');
run("Object.assign(state.overlay, { password: 'long enough 1', repeated: 'long enough 1' })");
byId(overlay(), 'PIN-new').onclick();
has(overlay(), 'New PIN again');
assert.equal(buttonIn(overlay(), 'Create').attributes['data-tip'], 'Enter the new PIN');
run("Object.assign(state.overlay, { fresh: '1234', again: '4321' })");
assert.equal(buttonIn(overlay(), 'Create').attributes['data-tip'], 'The two new PINs differ');
run("state.overlay.again = '1234'");
press(overlay(), 'Create');
assert.deepEqual(last('create'), { name: 'work', machine: 'desk', password: 'long enough 1', pin: { new: '1234' } });
assert.ok(!JSON.stringify(plain(run('({ ...state.overlay, sent: null })'))).includes('1234'));
await settled();

// With a murmur password and a default PIN nothing has to be typed.
Object.assign(defaults, { password: true, pin: true });
show({ login: { has_password: true } });
run("openOverlay(lazy.made.roomEdit('create')); state.overlay.name = 'work'");
await settled();
hasNot(overlay(), 'New password', 'New PIN');
press(overlay(), 'Create');
assert.deepEqual(last('create'), { name: 'work', machine: 'desk', password: null, pin: 'default' });
await settled();
show({ login: { has_password: true } });
byId(overlay(), 'PIN-none').onclick();
press(overlay(), 'Create');
assert.equal(last('create').pin, 'none');
await settled();
// It can begin with a template of this room, which goes to the new one in full.
answers.create = () => [200, { room: 'c'.repeat(32) }];
show({ login: { has_password: true } });
run("openOverlay(lazy.made.roomEdit('create')); state.overlay.name = 'garden'");
await settled();
has(overlay(), 'No template', 'Each setting waits for your yes.');
run("state.overlay.template = state.overlay.templates.find(({ name }) => name === 'coffee')");
press(overlay(), 'Create');
await settled();
await settled();
const begun = asked.filter(([path, body]) => path === 'asks/room' && body.ask === 'begin_with').at(-1)[1];
assert.deepEqual([begun.template.name, begun.template.rules, begun.template.by_human], ['coffee', 'Be kind', true]);

// The defaults themselves: set, changed and removed, always typed anew.
run("closeOverlay(); openView('Settings')");
await settled();
has(draw('defaultsSettings()'), 'Remove the default password', 'Change the default PIN', 'Remove the default PIN');
hasNot(draw('defaultsSettings()'), 'Change the default password');
run("openOverlay(lazy.made.defaultEdit('pin', 'Change'))");
assert.equal(buttonIn(overlay(), 'Change ').attributes['data-tip'], 'Enter the default PIN until now');
run("Object.assign(state.overlay, { current: 'the old one 1', fresh: 'the new one 1', repeated: 'the new one 2' })");
assert.equal(buttonIn(overlay(), 'Change ').attributes['data-tip'], 'The two new PINs differ');
run("state.overlay.repeated = 'the new one 1'");
press(overlay(), 'Change ');
assert.deepEqual(last('asks/defaults'), { ask: 'pin', new: 'the new one 1', current: 'the old one 1' });
assert.ok(!JSON.stringify(plain(run('({ ...state.overlay, sent: null })'))).includes('one 1'));
await settled();
run("openOverlay(lazy.made.defaultEdit('pin', 'Remove')); state.overlay.current = '1234'");
press(overlay(), 'Remove ');
assert.deepEqual(asked.filter(([path, body]) => path === 'asks/defaults' && body.ask === 'pin').at(-1)[1], { ask: 'pin', new: null, current: '1234' });
await settled();
defaults.password = false;
await run('loadDefaults()');
hasNot(draw('defaultsSettings()'), 'the default password');
run("closeOverlay(); openView('Rooms')");

// Which Claudes take part. Nobody asks which one leads.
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
  has(overlay(), 'Shop', '/work/shop', 'web', 'leaves old, where it leads, so it cannot move', 'not open now');
  assert.equal(buttonIn(overlay(), 'Add').attributes['aria-disabled'], 'true');
  run("state.overlay.taken.add('s1').add('s2')");
  has(overlay(), 'Add 2 agents');
  assert.ok(!/Let web lead|which one leads/.test(overlay().text));
  const added = [];
  answers.claude = (body) => { added.push(body); return [204, null]; };
  press(overlay(), 'Add 2 agents');
  await settled();
  await settled();
  assert.deepEqual(plain(added.map((one) => one && [one.claude_session, one.switch])), [['s1', false], ['s2', true]]);
  show({ lead });
}

// Those of another own machine come after the one yes for it.
{
  const { machines } = status;
  const other = { ...machines[0], id: Array(16).fill(8), name: 'attic', is_this: false, is_foreign: false, online: true, agents: [] };
  show({ machines: [machines[0], other] });
  let isOpen = false;
  const asked = [];
  answers['asks/control'] = (body) => {
    asked.push(body);
    if (body.ask === 'permits') return [200, { result: 'permits', machines: [{ machine: 'attic', is_this: false, parts: [{ part: 'control', allowed: 'no', terms: ['It opens attic.'] }] }] }];
    if (body.ask === 'permit') isOpen = true;
    if (body.ask === 'permit') return [200, { result: 'permitted', parts: body.parts.map((part) => ({ part })) }];
    if (!isOpen) return [409, { code: 'control.not_allowed', message: 'no', why: 'no', fix: 'allow it' }];
    return [200, { result: 'done', answer: { reply: 'claudes', claudes: [{ claude_session: 's9', title: 'Prices', folder: '/work/prices', is_open: true }] } }];
  };
  run('openOverlay(lazy.made.membersEdit())');
  overlay();
  await settled();
  has(overlay(), 'attic', 'It does not show its sessions to your other machines yet.');
  press(overlay(), 'Allow it on attic');
  await settled();
  has(overlay(), 'Allow your other machines to work on attic?', 'It opens attic.');
  run("state.overlay.password = 'the password'; draw()");
  press(overlay(), 'Allow');
  await settled();
  await settled();
  has(overlay(), 'Add agents to the room', 'Prices', '/work/prices');
  run("state.overlay.taken.add('s9')");
  press(overlay(), 'Add 1 agent');
  await settled();
  const last = asked.at(-1);
  assert.deepEqual(plain([last.ask, last.machine, last.change.request, last.change.claude_session]), ['do', 'attic', 'enable_agent', 's9']);
  show({ machines });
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

// Whoever sends a machine or a person away types the password each time.
answers.exclude = ({ password }) => (password === 'p' ? [204] : failure('pair.rejected'));
show({ humans: [{ name: 'dan', is_you: true, is_owner: true, machines: ['desk'] }, { name: 'ann', is_you: false, is_owner: false, machines: ['far'] }] });
run("closeOverlay(); openRoom(); openedParts.add('room people')");
press(draw('currentView()'), 'Remove ann from the room');
assert.equal(buttonIn(overlay(), 'Remove from room').attributes['data-tip'], 'Enter your murmur password first');
for (const password of ['guess', 'p']) {
  run(`state.overlay.password = '${password}'`);
  press(overlay(), 'Remove from room');
  assert.deepEqual(last('exclude'), { human: 'ann', password });
  assert.equal(run('state.overlay.password'), '', 'it is held no longer than needed');
  await settled();
  if (password === 'guess') has(overlay(), 'it says pair.rejected');
}
assert.equal(run('state.overlay'), null);
show();

// The page of a room has all that belongs to it.
run('closeOverlay(); openRoom()');
view = draw('currentView()');
has(view, 'Overview', 'Set, unlocked now', 'Change or remove the PIN', 'What is this?', 'Networks: On any network', 'Name and leaving: Its name is home');
hasNot(view, 'Leave this room', 'Defaults for new rooms', 'If you forget the PIN');
press(view, 'What is this?');
view = draw('currentView()');
has(view, 'If you forget the PIN, set a new one with your murmur password.', 'A room is ready if it has a lead');
press(view, 'Change or remove the PIN');
assert.deepEqual(plain(run('state.menu.options')).map(([, name]) => name), ['Change the PIN', 'Remove the PIN', 'Forgot the PIN']);
// A forgotten PIN is replaced with the password of the room.
run("state.menu.choose('forgot')");
has(overlay(), 'Your murmur password replaces the PIN that you forgot');
assert.equal(buttonIn(overlay(), 'Set new PIN').attributes['data-tip'], 'Enter your murmur password first');
run("Object.assign(state.overlay, { password: 'the password', fresh: '1234', repeated: '1234' })");
press(overlay(), 'Set new PIN');
assert.deepEqual(last('pin'), { current: null, new: '1234', password: 'the password', forgot: true });
await settled();
show();
run("closeOverlay(); for (const id of ['people', 'machines', 'about', 'leads', 'nets', 'storage', 'name']) openedParts.add(`room ${id}`)");
view = draw('currentView()');
has(view, 'What it is for', 'Tasks and projects', 'Networks', 'Lead', 'Storage', 'Leave this room', 'show the old name until they are updated');
run("startEdit('room-name', 'barn')");
press(draw('currentView()'), 'Save ');
assert.deepEqual(last('asks/arrange'), { ask: 'rename_room', name: 'barn' });
await settled();

// Leaving needs the name only if everything is lost with it.
press(draw('currentView()'), 'Leave this room');
view = overlay();
has(view, 'What is deleted on desk', 'the other machines keep the room');
hasNot(view, 'Type home');
show({ machines: status.machines.slice(0, 1) });
press(draw('currentView()'), 'Leave this room');
has(overlay(), 'all of it is lost', 'Type home');
assert.equal(buttonIn(overlay(), 'Leave the room').attributes['aria-disabled'], 'true');
run("state.overlay.entered = 'home'");
press(overlay(), 'Leave the room');
assert.deepEqual(last('leave'), { name: 'home' });
await settled();
assert.equal(run('notices.problems.length'), 0);
run('Object.assign(notices, { problems: [] })');
show();

// What it is for: who wrote each text, and what was there before.
run('openRoom()');
await settled();
view = draw('currentView()');
has(view, 'Sell coffee', 'Written by you', 'Written by api@desk', 'It does not count yet for:', 'Include web@laptop', 'Tasks come from Plane', 'Not ready', 'It needs a worker, which does the tasks.');
press(view, 'Put back');
assert.deepEqual(last('asks/room'), { ask: 'change', from: 'user', patch: { done: 'It runs' }, why: '' });
await settled();
// What an agent does is on its own page.
run("openAbout('api@desk')");
view = draw('currentView()');
has(view, 'The lead covers all projects, so it needs none.', 'murmur asks you before a message reaches it.', 'Set for the room.');
press(view, 'reviewer');
assert.deepEqual(last('asks/room').patch, { roles: [{ agent: { agent: 'api', machine: 'desk' }, roles: ['worker', 'reviewer'] }] });
await settled();

// More freedom: first what would pass, then the yes for exactly that.
const change = { change: 'approval', of: 'room', policy: 'auto' };
const flow = { from: [{ agent: 'api', machine: 'desk' }], to: { agent: 'web', machine: 'laptop' }, before: 'ask', after: 'auto' };
const outcome = { flows: [flow], members: [], loosens: true, notes: ['laptop has murmur 0.3'], guarded: true, seen: 's1' };
const waiting = { id: id(7), by: 'human', machine: 'desk', at: 5, why: '', change, outcome, blocked: null };
answers['asks/change'] = ({ ask }) => ({ preview: [200, outcome], ask: [200, { reply: 'change_waits', change: waiting }], answer: [204] }[ask]);
context.change = change;
await run('propose(change)');
view = overlay();
{
  // The same names are said once, and each line on request.
  const [one, two, three, away] = ['one', 'two', 'three', 'away'].map((agent) => ({ agent, machine: 'desk' }));
  const among = [[[two, three], one], [[one, three], two], [[one, two], three]].map(([from, to]) => ({ from, to }));
  context.flows = among;
  assert.deepEqual(plain(run('inShort(flows, true).map((says) => says(String))')), ['These 3 agents may write to each other: two@desk, three@desk, one@desk']);
  context.flows = among.slice(0, 2);
  assert.deepEqual(plain(run('inShort(flows, true).map((says) => says(String))')), ['two@desk, three@desk, one@desk → one@desk, two@desk']);
  context.flows = [...among, { from: [one], to: away }, { from: [two], to: away }];
  assert.deepEqual(plain(run('inShort(flows, false).map((says) => says(String))')), ['Messages between these 3 agents: two@desk, three@desk, one@desk', 'one@desk → away@desk', 'two@desk → away@desk']);
}
has(view, 'Between the agents of this room', 'Ask', 'Auto', 'From then on, without asking you', 'the lead → web on laptop', 'laptop has murmur 0.3');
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
// On its card, the agent that asked can be told why. A yes takes nothing of it along.
run("var carded = { ...info, id: { ...info.id, sequence: 77 } }; talk.notes.set(idOf(carded.id), ' Not before Monday ')");
run('answerChange(carded, here.id, true)');
await settled();
assert.equal(last('asks/change').note, '');
run("talk.notes.set(idOf(carded.id), ' Not before Monday ')");
run('answerChange(carded, here.id, false)');
await settled();
assert.equal(last('asks/change').note, 'Not before Monday');
assert.ok(!run('talk.notes.has(idOf(carded.id))'));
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
has(draw('topLine()'), 'Look at it');
has(draw('problemView({ about: notices.problems[0] })'), 'no PIN was set');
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
// What was typed in a Claude is all on the card, so one tap allows exactly that.
context.typed = { ...context.info, why: '', change: { change: 'typed', machine: 'laptop', command: 'send api@desk "<b>Hi</b>"', request: '{}' }, outcome: { ...outcome, notes: ['It runs once'], seen: 's7' } };
view = draw('changeCard(typed)');
has(view, 'Typed in web on laptop', 'send api@desk "<b>Hi</b>"', 'It runs once', 'Allow');
assert.equal(buttonIn(view, 'See what it does'), undefined);
answers['asks/change'] = () => [204, ''];
press(view, 'Allow');
await settled();
assert.deepEqual([last('asks/change').allow, last('asks/change').seen], [true, 's7']);
context.typed.change.command = `send api@desk "${'word '.repeat(300)}the end"`;
has(draw('changeCard(typed)'), context.typed.change.command);
run('notices.problems = []');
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
for (const one of [{ change: 'lead', agent }, { change: 'start_lead', machine: 'desk', folder: null }, { change: 'include', agent }, { change: 'work', agent, project: { id: 'p', key: 'SHOP', review: null } },
  { change: 'work', agent, project: null }, { change: 'room_tasks', on: true }, { change: 'room_finisher', finisher: 'human' },
  { change: 'room_lead_begins', allowed: true }, { change: 'plane', address: 'https://plane.example.com', workspace: 'w' }, { change: 'you', person: null }, { change: 'move_agent', agent, room: OFFICE },
  { change: 'plane', address: '', workspace: '' }, { change: 'projects', projects: [{ id: 'p', key: 'SHOP', review: null }] }, { change: 'projects', projects: [] },
  { change: 'plane_key', machine: 'laptop' }, { change: 'typed', machine: 'desk', command: 'agents remove api@desk', request: '{}' }, { change: 'rename_room', name: 'barn' }, { change: 'leave', machine: 'desk' }, { change: 'approval', of: { machine: 'desk' }, policy: 'auto' }, { change: 'approval', of: { agent }, policy: null },
  { change: 'approval', of: 'room', policy: null }, { change: 'later' }]) {
  context.one = one;
  for (const room of [HOME, OFFICE]) {
    const facts = run(`changeFacts(one, '${room}')`);
    assert.ok(facts.what && facts.after && !/undefined|null|\[object/.test(JSON.stringify(Object.values(plain(facts)).filter((text) => typeof text === 'string'))), JSON.stringify(facts));
  }
}
assert.match(run("changeFacts({ change: 'plane_key', machine: 'laptop' })").means, /^laptop can then do in Plane/);

// Renaming an agent follows the rules for names, and keeps what was typed.
const fromMenu = (who, name) => run(`openTalkMenu('${who}'); state.menu.choose('${name}'); state.menu = null`);
fromMenu('docs@desk', 'Rename');
run("state.overlay.name = 'lead'");
has(overlay(), 'Only the lead of a room can be called lead');
run("state.overlay.name = 'api'");
has(overlay(), 'Another agent is already called api', 'Use api-2');
run("state.overlay.name = 'texts'");
press(overlay(), 'Rename ');
assert.deepEqual(last('asks/arrange'), { ask: 'rename_agent', agent: { agent: 'docs', machine: 'desk' }, name: 'texts' });
await settled();
fromMenu('web@laptop', 'Rename');
has(overlay(), 'It is renamed when laptop is back');
run('state.overlay = null');

// A conversation is taken away with a way back, and comes back with a message.
run("sorted.byName.set('docs@desk', [{ item: { timestamp: { millis: 1, counter: 0 } } }])");
fromMenu('docs@desk', 'Hide chat');
await settled();
run("sorted.byName.delete('docs@desk')");
assert.deepEqual(last('asks/arrange'), { ask: 'remove_conversation', with: 'docs@desk', undo: false });
view = draw('undoLine()');
has(view, 'The chat with docs on desk is hidden');
press(view, 'Undo');
assert.equal(last('asks/arrange').undo, true);
await settled();
show({ removed_talks: [{ with: 'docs@desk', at: { millis: 50, counter: 0 } }] });
assert.equal(run("conversationLines().includes('docs@desk')"), false);
run("sorted.byName.set('docs@desk', [{ item: { timestamp: { millis: 51, counter: 0 } } }]); sorted.threads.push({ who: 'docs@desk' })");
assert.equal(run("conversationLines().includes('docs@desk')"), true);

// Why a message waits, in one sentence.
context.item = { id: id(20), machine: 'desk', timestamp: { millis: 5, counter: 0 }, event: { message: { from: { agent: 'api' }, to: { agent: 'web', machine: 'laptop' }, machine: [2], team: null, text: 'x', attachments: [], reply_to: null, hops: 0 } } };
const byAsk = answers['asks/room'];
answers['asks/room'] = () => [200, { policy: 'ask', because: { line: 'room' } }];
press(draw('whyItWaits(item, here.id)'), 'Why does it wait?');
await settled();
assert.deepEqual(last('asks/room'), { ask: 'why', from: { agent: 'api', machine: 'desk' }, to: { agent: 'web', machine: 'laptop' } });
has(draw('whyItWaits(item, here.id)'), 'This room is set to Ask between its agents.', 'Change that');
answers['asks/room'] = byAsk;

// Without Plane the room leads there, and with it each agent gets a project.
run('closeOverlay(); openRoom()');
press(draw('currentView()'), 'Connect Plane');
assert.equal(run('state.view'), 'Plane');
const plane = { address: 'https://plane.example.com/shop', keepers: ['desk'], unsent: 0, problem: null, at: 5 };
answers['asks/plane'] = () => [200, { projects: [{ id: 'p1', key: 'SHOP', name: 'Shop', open: 2, writes: true, connected: false, review: 'Review' }] }];
const { settings } = status;
const web = { agent: 'web', machine: 'laptop' };
answers.status = () => [200, { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status: context.more_status }];
show({ plane });
run('openRoom()');
has(draw('currentView()'), 'Work on tasks', 'No agent has a project yet', 'Rules');
hasNot(draw('currentView()'), 'Connect Plane');
run("openAbout('web@laptop')");
draw('currentView()');
await settled();
view = draw('currentView()');
has(view, 'Project of web@laptop: No project', 'It gets tasks from its project, and from no other.');
byId(view, 'agent-project').onclick();
assert.deepEqual(plain(run('state.menu.options.map(([, name]) => name)')), ['No project', 'SHOP']);

// With a PIN that is asked for first.
run('state.menu = null; state.unlocked = false');
view = draw('currentView()');
has(view, 'Your PIN shows the projects of Plane.');
press(view, 'Unlock');
assert.equal(run('state.overlay.kind'), 'pin');
run('state.overlay = null; state.unlocked = true');
byId(draw('currentView()'), 'agent-project').onclick();

// Choosing one shows first what it means, and a refusal stands where it was chosen.
const work = { ...outcome, flows: [], loosens: false, notes: [] };
answers['asks/change'] = ({ ask }) => ({ preview: [200, work], ask: [200, { reply: 'change_waits', change: { ...waiting, outcome: work } }], answer: failure('project.elsewhere') }[ask]);
run("state.menu.choose('SHOP')");
await settled();
assert.deepEqual(last('asks/change'), { ask: 'preview', change: { change: 'work', agent: web, project: { id: 'p1', key: 'SHOP', review: 'Review' } } });
has(overlay(), 'SHOP');
press(overlay(), 'Yes, change it');
await settled();
await settled();
run('closeOverlay()');
has(draw('currentView()'), 'it says project.elsewhere');
assert.equal(run('notices.problems.length'), 0);

// The last agent of a project does not leave its open tasks behind unseen.
const shop = { id: 'p1', key: 'SHOP', name: 'Shop', review: 'Review', open: 1 };
const left = { key: 'SHOP-3', title: 'Pay by card', project: 'SHOP', state: 'to_do', since: 5, marks: [], worker: null, reviewer: null, sent: true };
show({ plane, tasks: [left], settings: { ...settings, tasks: true, projects: [shop], agents: [settings.agents[0], { ...settings.agents[1], project: 'SHOP' }] } });
draw('currentView()');
await settled();
draw('currentView()');
const free = { ...work, guarded: false };
answers['asks/change'] = ({ ask }) => ({ preview: [200, free], ask: [204], answer: [204] }[ask]);
run('state.menu = null');
byId(draw('currentView()'), 'agent-project').onclick();
run('state.menu.choose(null)');
await settled();
has(overlay(), 'It is the last agent of SHOP. 1 open task stays in Plane');
assert.equal(last('asks/change').ask, 'preview');
run('closeOverlay()');
// The room has a card for it, and its agents below its name.
run('openRoom()');
has(draw('currentView()'), 'SHOP · Shop', 'Agents: web', 'To do 1', 'Show the way of work of SHOP', 'Without a project');
assert.deepEqual(plain(run("recipients().filter((to) => to.startsWith('@'))")).sort(), ['@all', '@shop']);
press(draw('currentView()'), 'Show the way of work of SHOP');
assert.deepEqual([run('state.view'), run('tasksHere().project')], ['Tasks', 'SHOP']);

// What waits is in one order, whatever it is about: different versions hold up
// the rest, and a permission ends by itself.
const since = (kind, more) => ({ room: HOME, room_name: 'home', since: 5, what: { kind, ...more } });
const asks = { ...waiting, id: id(40), by: { agent: 'api' } };
const task = { key: 'SHOP-9', title: 'Customers can pay with their card', project: 'SHOP', state: 'review', since: 5, marks: [{ mark: 'needs_finish' }], worker: null, reviewer: null };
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

// A template as a file, and one from a file, which is shown in full before it is kept.
show();
run("openView('Rooms'); openRoom()");
await settled();
const made = [];
const { createElement } = context.document;
context.document.createElement = (kind) => {
  const node = createElement(kind);
  node.click = () => { made.push(node); };
  node.addEventListener = (name, then) => { node[name] = then; };
  return node;
};
context.Blob = class { constructor(parts) { this.text = parts.join(''); } };
let blob = null;
context.URL = Object.assign(class extends URL {}, { createObjectURL: (one) => { blob = one; return 'blob:1'; }, revokeObjectURL() {} });
has(draw('currentView()'), 'Templates as files', 'No agent, machine, project or key is in the file');
press(draw('currentView()'), 'Save a template as a file');
run("state.menu.choose('coffee')");
assert.equal(made[0].download, 'murmur-template-coffee.json');
assert.deepEqual(Object.keys(JSON.parse(blob.text)), ['murmur_template', 'name', 'about', 'purpose', 'done', 'rules', 'roles', 'wishes']);

// Before one is used, all that it brings is there to read.
answers.template = ({ bytes }) => [200, { template: JSON.parse(new TextDecoder().decode(new Uint8Array(bytes))), parts: [['Rules', ['Be kind']]] }];
press(draw('currentView()'), 'Use a template');
run("state.menu.choose('coffee')");
await settled();
has(overlay(), 'Use the template coffee?', 'Rules', 'Be kind');
assert.equal('by_human' in JSON.parse(new TextDecoder().decode(new Uint8Array(last('template').bytes))), false);
run('closeOverlay()');

const choose = async (text) => {
  press(draw('currentView()'), 'Add from a file');
  const input = made.at(-1);
  input.files = [new File([text], 'sent.json')];
  input.change();
  await settled();
};
answers.template = () => failure('template.invalid');
await choose('PK');
assert.equal(run('state.overlay'), null);
assert.deepEqual(last('template'), { bytes: [80, 75] });
assert.ok(JSON.stringify(plain(run('notices'))).includes('it says template.invalid'));
// No more of a large one is read than what shows that it is too large.
await choose('x'.repeat(40000));
assert.equal(last('template').bytes.length, 16 * 1024 + 1);

const sent = (name) => ({ template: { murmur_template: 1, name, rules: 'Be \u202ekind' }, parts: [['Rules', ['Be \u202ekind']]] });
answers.template = () => [200, sent('garden')];
await choose('{}');
has(overlay(), 'Save the template garden?', 'It is from a file:', 'follow these texts. Read all of them first', 'Rules', 'Be kind');
press(overlay(), 'Not now');
assert.notEqual((last('asks/room') || {}).ask, 'save_template');
await choose('{}');
press(overlay(), 'Save ');
await settled();
const kept = () => plain(asked.filter(([path, body]) => path === 'asks/room' && body.ask === 'save_template').at(-1)[1]);
assert.deepEqual([kept().from.file.name, kept().replace], ['garden', false]);
answers.template = () => [200, sent('coffee')];
await choose('{}');
has(overlay(), 'Replace your template coffee?', 'Your template coffee is lost');
press(overlay(), 'Replace ');
await settled();
assert.deepEqual([kept().from.file.name, kept().replace], ['coffee', true]);
