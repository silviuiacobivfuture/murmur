// Messages without an address: who gets them, in which room, and that nothing written is
// lost. The server is imitated: it notes what is asked and gives what is set.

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
  lead: { agent: 'api', machine: 'desk' },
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
  'asks/room': ({ ask }) => (ask === 'templates' ? [200, { templates: [{ template: { name: 'build', about: 'Makes things', roles: [{ role: 'worker', count: 2 }] }, built_in: true }] }] : [204]),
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
  Node, URL, console, fetch: counted(fetch), AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout,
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
// Modules: their names are their own.
for (const file of ['more', 'inside', 'machines', 'chat']) run(`(() => { ${listed(`src/${file}.rs`)} })()`);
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

const place = (room, name, agent, leads, project) => ({ room, room_name: name, to: { agent, machine: 'desk' }, leads, project });
const places = [place(OFFICE, 'office', 'reports', true, null), place(HOME, 'home', 'api', false, 'Web shop')];
const found = (sure, failed) => [200, { reply: 'routed', places, sure, ...(failed ? { failure: failed } : {}) }];
const sent = () => asked.filter(([name]) => name === 'send');
const field = () => byId(overlay(), 'route-text');
const write = (text) => field().oninput({ target: { value: text } });
const enter = (more = {}) => field().onkeydown({ key: 'Enter', preventDefault() {}, ...more });
const open = async (query = '') => {
  run("openOverlay(finder('write'))");
  run(`state.overlay.query = '${query}'`);
  overlay();
  run('state.overlay.submit()');
  await settled();
};
answers.send = ({ to }) => { const [agent, machine] = to.split('@'); return [200, [{ to: { agent, machine }, state: 'delivered' }]]; };

// It is the first one to choose, and the last if a name was typed.
const names = (query, purpose = 'write') => plain(run(`find({ ...finder('${purpose}'), query: '${query}' })`)).map((one) => (one.router ? 'murmur' : one.to || one.view || 'clipboard'));
assert.equal(names('')[0], 'murmur');
assert.equal(names('', 'files')[0], 'murmur');
assert.deepEqual(names('api').at(-1), 'murmur');
assert.equal(names('api')[0], 'api@desk');
assert.deepEqual(names('fix the login'), ['murmur']);
assert.ok(!names('', 'go').includes('murmur'));
run('layout.isOpen = true');
assert.equal(names('', 'go')[0], 'murmur');
// Enter takes the first, so the search in all texts comes after it.
const deeds = plain(run("find({ ...finder('go'), query: 'fix the login' })"));
assert.deepEqual(deeds, [{ router: true }, { all: 'fix the login' }]);
run('layout.isOpen = false');

// Sure: it goes out once, in the room of the agent, with the Human's own words.
await open('fix the login');
has(overlay(), 'New message', 'Let agents work together');
assert.equal(run('unaddressed.draft.text'), 'fix the login');
write('fix the search');
answers['asks/route'] = ({ ask }) => (ask === 'find' ? found(true) : [200, { reply: 'router', always_ask: false }]);
enter({ shiftKey: true });
assert.equal(asked.filter(([name]) => name === 'asks/route').length, 0);
enter();
enter();
has(overlay(), 'Looking for who gets it');
await settled();
await settled();
assert.deepEqual(last('asks/route'), { ask: 'find', text: 'fix the search', files: [] });
assert.equal(sent().length, 1);
assert.deepEqual(plain(sent()[0]), ['send', { to: 'reports@desk', text: 'fix the search', reply_to: null, files: [], together: true }, OFFICE]);
assert.equal(run('state.overlay'), null);
assert.equal(run('unaddressed.draft'), null);
assert.equal(run('notices.done.text'), 'Sent to reports@desk in office');
assert.equal(run('here.id'), HOME);
assert.deepEqual(plain(run('notices.done.open')), { room: OFFICE, view: 'Messages', who: 'reports@desk' });

// Not sure: nothing is sent before the Human chose.
answers['asks/route'] = () => found(false);
await open();
write('fix it');
enter();
await settled();
let view = overlay();
has(view, 'Who gets it?', 'nothing was sent yet', 'reports@desk', 'office · lead', 'api@desk', 'home · Web shop');
assert.equal(sent().length, 1);
press(view, 'Back');
assert.equal(field().value, 'fix it');
enter();
await settled();
// The arrows choose, and Enter sends.
view = overlay();
const key = (name) => run(`overlayKey({ key: '${name}' })`);
const focus = (id) => run(`document.activeElement = { nodeName: 'BUTTON', id: '${id}' }`);
focus('place-0');
assert.equal(key('ArrowDown'), true);
byId(overlay(), 'place-1').onfocus();
focus('place-1');
assert.equal(key('Enter'), true);
await settled();
run("document.activeElement = { nodeName: 'BODY' }");
assert.deepEqual(plain(sent().at(-1)).slice(1), [{ to: 'api@desk', text: 'fix it', reply_to: null, files: [], together: true }, HOME]);
assert.equal(run('notices.done.text'), 'Sent to api@desk in home');

// Somebody else gets the text as a draft, after what was already there.
await open();
write('for docs');
enter();
await settled();
press(overlay(), 'Someone else');
run("talk.drafts.set('docs@desk', { ...newDraft(), text: 'before' }); state.overlay.query = 'docs'");
overlay();
run('state.overlay.submit()');
assert.equal(run("talk.drafts.get('docs@desk').text"), 'before\n\nfor docs');
assert.equal(run('unaddressed.draft'), null);
assert.equal(sent().length, 2);
run('talk.drafts.clear()');

// Without an answer of Claude, the reason is above the list.
answers['asks/route'] = () => found(false, { code: 'route.failed', message: 'Claude did not choose', why: 'w', fix: 'choose the agent yourself' });
await open();
write('one more');
enter();
await settled();
has(overlay(), 'Claude did not choose', 'choose the agent yourself', 'Nothing was sent', 'reports@desk');

// The room of the agent asks for its own PIN, and it then goes on.
let isOpen = false;
const { send } = answers;
answers.send = (body) => (isOpen ? send(body) : failure('control.locked'));
answers.unlock = () => { isOpen = true; return [204]; };
press(overlay(), 'Send to reports@desk');
await settled();
has(overlay(), 'Enter the PIN of office');
// Without it nothing is lost.
run('closeOverlay()');
has(overlay(), 'the PIN was not entered');
assert.equal(run('unaddressed.draft.text'), 'one more');
enter();
await settled();
press(overlay(), 'Send to reports@desk');
await settled();
run("state.overlay.current = '2222'");
press(overlay(), 'Continue');
await settled();
await settled();
assert.equal(asked.filter(([name]) => name === 'unlock').at(-1)[2], OFFICE);
assert.deepEqual(plain(sent().at(-1)).slice(1), [{ to: 'reports@desk', text: 'one more', reply_to: null, files: [], together: true }, OFFICE]);
assert.equal(run('unaddressed.draft'), null);
assert.equal(run('state.overlay'), null);

// A failure is told where it was written, and the text stays, also when it is closed.
answers['asks/route'] = () => failure('route.nobody');
await open();
write('keep me');
enter();
await settled();
has(overlay(), 'it says route.nobody', 'Send');
run('closeOverlay()');
assert.equal(run('unsentDrafts()'), 1);
await open();
assert.equal(run('unaddressed.draft.text'), 'keep me');

// Whoever closes it while murmur looks does not want it sent.
answers['asks/route'] = () => found(true);
const before = sent().length;
enter();
run('closeOverlay()');
await settled();
assert.equal(sent().length, before);
assert.equal(run('unaddressed.draft.text'), 'keep me');

// Files wait until the computer has them.
run("unaddressed.draft.files.push({ ...asUpload({ name: 'plan.pdf', size: 5, type: '' }), share: 0.5 }); openOverlay(lazy.made.routeEdit())");
has(overlay(), 'plan.pdf', 'File, 5 B, 50%');
assert.equal(buttonIn(overlay(), 'Send ').attributes['data-tip'], 'The files are still being uploaded');
run("unaddressed.draft.files[0].id = 'f'.repeat(32)");
enter();
await settled();
await settled();
assert.deepEqual(plain(last('asks/route').files), ['plan.pdf']);
assert.deepEqual(plain(last('send').files), ['f'.repeat(32)]);

// The setting belongs to the computer.
let always = false;
answers['asks/route'] = (body) => {
  if (body.ask === 'show') return [200, { reply: 'router', always_ask: always }];
  always = body.always_ask;
  return [204];
};
// The other files of this view do not matter here.
run('for (const one of [ownScript, soundScript, sheets, lazy, backupScript]) if (!one.made) Object.assign(one, { loading: null, failure: OFFLINE })');
run(`(() => { ${listed('src/settings.rs')} })()`);
run("openSettings('router')");
await settled();
view = draw('currentView()');
has(view, 'Always show me who gets a message first', 'If none runs, murmur sends at once when it is sure, and asks when it is not.');
byId(view, 'always-ask').onchange({ target: { checked: true } });
await settled();
await settled();
assert.equal(always, true);
assert.equal(byId(draw('currentView()'), 'always-ask').attributes.checked, '');
assert.equal(run('notices.problems.length'), 0);

// The router is an agent of its own. Turned on here, it is above all chats.
const routerNow = { state: 'off' };
const message = { id: id(1), machine: 'desk', timestamp: { millis: 1, counter: 0 }, event: { message: { from: 'user', to: 'router@desk', text: 'the search is slow', attachments: [] } } };
const handedOn = (name, more = {}) => ({ message: id(1), room: HOME, room_name: 'home', to: { agent: name, machine: 'desk' }, note: '', entry: id(2), ...more });
const step = (sequence, handed) => ({ id: id(sequence), machine: 'desk', timestamp: { millis: sequence, counter: 0 }, event: { routed: JSON.stringify({ handed }) } });
let talked = [step(2, handedOn('api', { note: 'It works on the web shop' })), message];
always = false;
answers.say = () => [200, []];
answers['asks/route'] = ({ ask, on }) => {
  if (ask === 'turn') routerNow.state = on ? 'ready' : 'off';
  if (ask === 'chat') return [200, talked];
  if (ask === 'places') return [200, { targets: [{ room: OFFICE, room_name: 'office', to: { agent: 'reports', machine: 'desk' }, leads: true, is_open: false, project: null, title: '' }] }];
  if (ask === 'elsewhere') return [200, { handed: handedOn('reports', { by_human: true }), taken_back: true }];
  return [200, { reply: 'router', always_ask: always, router: routerNow }];
};
byId(draw('currentView()'), 'router-on').onchange({ target: { checked: true } });
await settled();
assert.ok(asked.some(([, body]) => body.ask === 'turn' && body.on === true));
run("talk.filter = ''; openView('Messages')");
show();
hasNot(draw('currentView()'), 'Finds who gets your message');
show({ router: { state: 'here' } });
has(draw('currentView()'), 'Router', 'Ready', 'Finds who gets your message');

// It gets the words, and no quick Claude is asked.
const count = (ask) => asked.filter(([name, body]) => name === 'asks/route' && body.ask === ask).length;
const quick = count('find');
run('unaddressed.draft = null; routing.always = null');
await open();
has(overlay(), 'Your router finds the room and the agent');
write('the search is slow');
enter();
await settled();
await settled();
assert.deepEqual(plain(last('say')), { text: 'the search is slow', files: [] });
assert.equal(count('find'), quick);
assert.equal(run('unaddressed.draft'), null);
assert.equal(run('state.view'), 'Router');
await settled();
view = draw('currentView()');
has(view, 'the search is slow', 'Sent to api@desk in home', 'It works on the web shop');
hasNot(view, 'Send it myself');

// Another agent gets it, and the chat then shows only that one.
press(view, 'Send elsewhere');
await settled();
has(overlay(), 'Who gets it instead?', 'office · lead · closed');
talked = [step(3, handedOn('reports', { room: OFFICE, room_name: 'office', by_human: true })), ...talked];
press(overlay(), 'Send to reports@desk');
await settled();
await settled();
assert.deepEqual(plain(asked.findLast(([, body]) => body.ask === 'elsewhere')[1]), { ask: 'elsewhere', message: id(1), room: OFFICE, to: { agent: 'reports', machine: 'desk' } });
assert.equal(run('state.overlay'), null);
view = draw('currentView()');
has(view, 'You sent it to reports@desk in office');
hasNot(view, 'Sent to api@desk');

// It went away meanwhile: the quick way finds the agent, and nothing is lost.
answers.say = () => failure('route.away');
const route = answers['asks/route'];
answers['asks/route'] = (body) => (body.ask === 'find' ? found(false) : route(body));
await open();
write('and the filter');
enter();
await settled();
await settled();
has(overlay(), 'Who gets it?', 'nothing was sent yet');
assert.equal(run('unaddressed.draft.text'), 'and the filter');

// Whoever wants to see each address first never gives it to the router.
run('closeOverlay(); unaddressed.draft = null; routing.always = null');
always = true;
const says = asked.filter(([name]) => name === 'say').length;
await open();
write('show me first');
enter();
await settled();
await settled();
assert.equal(asked.filter(([name]) => name === 'say').length, says);
has(overlay(), 'Who gets it?');

// What the router asks back is in the Inbox, in no room, until its chat was on the screen.
run('closeOverlay(); unaddressed.draft = null');
const question = { id: id(7), machine: 'desk', timestamp: { millis: 7, counter: 0 }, event: { answer: { from: 'router', to: id(1), text: 'The shop or the office?' } } };
const unread = { items: [{ session: '', session_name: 'router', what: { kind: 'answer', item: question } }], more: false };
const quickly = { id: id(8), machine: 'desk', timestamp: { millis: 8, counter: 0 }, event: { routed: JSON.stringify({ quick: { text: 'Print the labels', files: 2, room: OFFICE, room_name: 'office', to: { agent: 'reports', machine: 'desk' }, entry: id(9) } }) } };
talked = [quickly, question, ...talked];
answers['asks/route'] = route;
answers.inbox = () => [200, unread];
answers.read = () => {
  unread.items = [];
  return [204];
};
run("openView('Home'); loadInbox()");
await settled();
assert.equal(run('newAnswers().length'), 1);
assert.equal(run('newAnswers()[0].room'), '');
run("openView('Router'); loadRouterTalk()");
await settled();
view = draw('currentView()');
// What took the quick way stands there too, and cannot go elsewhere from here.
has(view, 'The shop or the office?', 'Print the labels', '2 files', 'Sent to reports@desk in office without the router');
await settled();
assert.deepEqual(plain(last('read')), { answers: [id(7)] });
await settled();
assert.equal(run('newAnswers().length'), 0);
