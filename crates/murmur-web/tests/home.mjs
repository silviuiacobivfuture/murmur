// Home and the navigation: what waits in all rooms, answered without going
// there, and places that older versions remembered. The server is imitated.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { counted, quiet } from './quiet.mjs';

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
  remove() {}
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join(' '); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
const storage = () => {
  const kept = new Map();
  return {
    kept, getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value), removeItem: (key) => kept.delete(key),
  };
};
const HOME = 'a'.repeat(32);
const OFFICE = 'b'.repeat(32);

// What the server was asked, and what it says: by room, then by path.
const asked = [];
const answers = {};
const later = () => new Promise((ok) => { setTimeout(ok, 5); });
const fetch = async (path, { body }) => {
  const [, room, name] = /^\/api\/(?:([0-9a-f]{32})\/)?(\w+)/.exec(path);
  asked.push([room || '', name, body && JSON.parse(body)]);
  await later();
  const [status, reply] = await answers[name](room, body && JSON.parse(body));
  return { status, ok: status < 300, text: async () => (reply ? JSON.stringify(reply) : '') };
};

const context = vm.createContext({
  Node, URL, console, fetch: counted(fetch), AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout,
  document: {
    hidden: false, createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), addEventListener() {},
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(), querySelector: () => ({}),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' },
  location: { hash: '', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} },
  sessionStorage: storage(), localStorage: storage(),
  innerWidth: 1280,
});
context.window = context;
const filesOf = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const listed = filesOf('src/assets.rs');
// The Inbox comes in a script of its own, before the page starts here.
listed.splice(-1, 0, ...filesOf('src/inbox.rs'));
const start = () => vm.runInContext(listed.map((path) => fs.readFileSync(path, 'utf8')).join('\n'), context);
const run = (code) => vm.runInContext(code, context);
const viewOf = (code) => run(`h('div', null, ${code})`);
const press = (view, label) => {
  const [found] = view.find((node) => node.onclick && node.text.includes(label));
  assert.ok(found, `${label} in ${view.text}`);
  found.onclick();
};
const settled = () => quiet(12);

// The same address in both rooms, but another agent with another title.
const entry = (author, sequence, event) => ({
  id: { author: [author], sequence }, machine: 'lap', timestamp: { millis: sequence, counter: 0 }, event, state: null, reason: null, other_human: null,
});
const message = (author, sequence, text = 'Hello') => entry(author, sequence, {
  message: { from: { agent: 'docs' }, to: { agent: 'web', machine: 'lap' }, machine: [author], team: null, text, attachments: [], reply_to: null, hops: 0 },
});
const world = {
  [HOME]: { name: 'home', waiting: [['approval', message(1, 10)]], pin: null, open: true },
  [OFFICE]: {
    name: 'office', pin: '2222', open: false,
    waiting: [['approval', message(2, 11)], ['question', entry(2, 12, { question: { from: 'docs', text: 'Which blue?', why: '', options: ['Dark'] } })],
      ['answer', entry(2, 13, { answer: { from: 'docs', to: { author: [2], sequence: 1 }, team: null, text: 'It is done' } })]],
  },
};
const statusOf = (id) => ({
  now: Date.now(), phone: 'phone', unlocked: world[id].open, problems: [],
  status: {
    room: world[id].name, pin_set: Boolean(world[id].pin), transfers: [], phones: [], questions: [],
    approvals: world[id].waiting.filter(([kind]) => kind === 'approval').map(([, item]) => item),
    machines: [{
      id: [id === HOME ? 1 : 2], name: 'lap', online: true, is_this: true,
      agents: ['docs', 'web'].map((name) => ({ name, title: `${name} at ${world[id].name}`, status: 'idle', policy: { policy: 'ask', source: 'default' } })),
    }],
    rooms: Object.keys(world).map((other) => ({
      id: other, name: world[other].name, is_shown: other === id, is_own: other === HOME, owner: 'ann', machines: 1, online: 1, agents: [],
      waiting: world[other].waiting.length,
    })),
  },
});
const settle = (id, key) => { world[id].waiting = world[id].waiting.filter(([, item]) => item.id.sequence !== key.sequence); };
const locked = [409, { code: 'control.locked', message: 'this needs the PIN', why: 'w', fix: 'f' }];
Object.assign(answers, {
  status: (id) => [200, statusOf(id || HOME)],
  history: () => [200, []],
  inbox: () => [200, { items: Object.entries(world).flatMap(([room, { name, waiting }]) =>
    waiting.map(([kind, item]) => ({ room, room_name: name, what: { kind, item } }))), more: false }],
  decide: (id, body) => {
    if (!world[id].open) return locked;
    settle(id, body.message);
    return [204];
  },
  send: (id, body) => {
    if (!world[id].open) return locked;
    settle(id, body.reply_to);
    return [200, []];
  },
  read: (id, body) => {
    body.answers.forEach((key) => settle(id, key));
    return [204];
  },
  unlock: (id, { pin }) => {
    if (pin !== world[id].pin) return [409, { code: 'control.wrong_pin', message: 'that is not the PIN', why: 'w', fix: 'f' }];
    world[id].open = true;
    return [204];
  },
});

start();
// The first screen has what waits in both rooms, and names them.
assert.equal(run('state.view'), 'Home');
// The page has asked for all of it by itself.
await settled();
assert.equal(run('here.id'), HOME);
const all = viewOf('homeView()').text;
for (const part of ['3 waiting, 1 new answer', 'docs at home', 'of ann, not yours', 'Which blue?', 'docs on lap answered you', 'It is done']) {
  assert.ok(all.includes(part), `${part} in ${all}`);
}
// Titles belong to one room, though the addresses are the same.
assert.ok(!all.includes('docs at office'), all);
assert.equal(run('waitingIn("Approvals")'), 3);

// Answering in the other room: a wrong PIN there, then the right one.
const allowInOffice = () => run(`{ const [, one] = blocking(); decide(one.what.item, true, one.room); }`);
asked.length = 0;
allowInOffice();
assert.equal(run('mustStay()'), null);
await settled();
assert.equal(run('state.overlay.kind'), 'pin');
assert.ok(viewOf('pinView(state.overlay)').text.includes('Enter the PIN of office'));
const givePin = async (pin) => {
  run(`state.overlay.current = '${pin}'; submitPin(state.overlay)`);
  await settled();
};
await givePin('1111');
assert.equal(run('state.overlay.failure.code'), 'control.wrong_pin');
assert.equal(world[OFFICE].waiting.length, 3);
await givePin('2222');
assert.equal(run('state.overlay'), null);
assert.equal(world[OFFICE].waiting.length, 2);
assert.ok(run('notices.done.text').endsWith('in office'), run('notices.done.text'));
// The page still shows the first room, and nothing was asked of that one.
assert.equal(run('here.id'), HOME);
assert.equal(world[HOME].waiting.length, 1);
assert.ok(asked.filter(([, name]) => ['decide', 'unlock'].includes(name)).every(([room]) => room === OFFICE));
assert.equal(run('notices.problems.length'), 0);

// Without the PIN nothing happens, and it says where.
world[OFFICE].open = false;
run('{ const one = blocking()[1]; notes.set(idOf(one.what.item.id), "Dark blue"); answerQuestion(one.what.item, "Dark", one.room); }');
await settled();
run('closeOverlay()');
assert.ok(run('notices.problems[0].title').endsWith('in office'));
run('dismissProblem()');
// What was written is kept, also after going to another room and back.
await run('load()');
assert.equal(run('notes.size'), 1);

// Two rooms can ask for their PIN at once, and each gets its own.
world[HOME].pin = '1111';
world[HOME].open = false;
run('{ const [a, b] = blocking(); decide(a.what.item, false, a.room); answerQuestion(b.what.item, "Dark", b.room); }');
await settled();
const [first, second] = [run('state.overlay.room'), run('state.overlay.under.room')];
assert.deepEqual([first, second].sort(), [HOME, OFFICE]);
await givePin(world[first].pin);
assert.equal(run('state.overlay.room'), second);
await givePin(world[second].pin);
assert.equal(run('state.overlay'), null);
assert.deepEqual([world[HOME].waiting.length, world[OFFICE].waiting.length], [0, 1]);
assert.equal(run('notes.size'), 0);
assert.equal(run('waitingIn("Home")'), 0);

// Opening an answer leads to the agent's work in its room, marks it as read, and back to Home.
context.innerWidth = 390;
press(viewOf('homeView()'), 'answered you');
await settled();
assert.deepEqual([run('here.id'), run('state.view'), run('workedBy()')], [OFFICE, 'Work', 'docs@lap']);
assert.equal(world[OFFICE].waiting.length, 0);
assert.equal(run('isAlone()'), true);
run('rememberPlace(); goBack()');
assert.equal(run('state.view'), 'Home');
assert.ok(viewOf('homeView()').text.includes('Continue with docs at office'));
// While a message is on its way, no place in another room opens.
run("pending.set(99, { kind: 'send', to: 'docs@lap' }); goTo({ room: rooms()[0].id, view: 'Agents' }); pending.clear()");
assert.equal(run('here.id'), OFFICE);

// One that is on screen counts as read by itself.
world[HOME].waiting.push(['answer', entry(1, 20, { answer: { from: 'web', to: { author: [1], sequence: 1 }, team: null, text: 'Ready' } })]);
await run('loadInbox()');
run(`goTo({ room: '${HOME}', view: 'Messages', who: 'web@lap' })`);
await settled();
await run('loadHistory()');
run('noteRead()');
await settled();
assert.equal(world[HOME].waiting.length, 0);

// If the list cannot be loaded, the shown room still has its own.
world[HOME].waiting.push(['approval', message(1, 21, 'line\n'.repeat(30))]);
const { inbox } = answers;
answers.inbox = () => [500, { code: 'murmur.unfinished', message: 'not built yet', why: 'w', fix: 'f' }];
run('forgetInbox()');
await run('load()');
await settled();
const alone = viewOf('homeView()').text;
assert.ok(alone.includes('Other rooms may have more: not built yet') && alone.includes('1 waiting'), alone);
// A long message says that it is cut.
assert.ok(alone.includes('Show the whole message'));
answers.inbox = inbox;

// The cards of both rooms, in groups: Claude's questions, permissions, messages between
// agents, and what murmur needs. Other views have a bar.
run('forgetInbox()');
const dialog = (author, sequence, ask) => entry(author, sequence, { dialog: { from: 'docs', ask } });
const colour = { questions: [{ text: 'Which red?', header: 'Red', several: false, options: [{ label: 'Dark', description: '' }] }], permission: null };
const command = { permission: { tool: 'Bash', detail: 'echo hello', is_cut: false } };
world[OFFICE].waiting = [['dialog', dialog(2, 30, colour)], ['dialog', dialog(2, 31, command)]];
const away = { agent: { agent: 'lead', machine: 'lap' }, since: Date.now() };
const extra = [['leaderless', away]].map(([kind, more]) => ({ room: OFFICE, room_name: 'office', what: { kind, ...more } }));
answers.inbox = async () => {
  const [status, reply] = await inbox();
  return [status, { ...reply, items: [...reply.items, ...extra] }];
};
await run('load()');
await settled();
assert.equal(run('here.id'), HOME);
assert.deepEqual(JSON.parse(run('JSON.stringify(blocking().map(({ what }) => what.kind))')), ['dialog', 'approval', 'dialog', 'leaderless']);
context.innerWidth = 1280;
const cards = viewOf('homeView()').text;
const order = ['Which red?', 'The whole command', 'docs at home', 'belongs to ann. Only ann'].map((text) => cards.indexOf(text));
assert.deepEqual(order, order.toSorted((a, b) => a - b), cards);
assert.ok(order[0] > 0 && cards.includes('All 4') && cards.includes('Rooms: all 4'), cards);
assert.equal(run('waitingIn("Home")'), 4);
for (const [view, width] of [['Agents', 390], ['Agents', 1280]]) {
  context.innerWidth = width;
  run(`state.view = '${view}'`);
  assert.ok(viewOf('topLine()').text.includes('docs on lap wants to run a command'), view);
}
context.innerWidth = 390;
// One line for all of it, the most urgent first.
const lines = JSON.parse(run('JSON.stringify(topThings().map(([, , text]) => text))'));
assert.deepEqual([lines.length, lines[0]], [4, 'docs on lap wants to run a command · office']);
assert.ok(!viewOf('topLine()').text.includes('Inbox'), viewOf('topLine()').text);
context.innerWidth = 1280;
assert.ok(viewOf('topLine()').text.includes('3 more in the Inbox'), viewOf('topLine()').text);
// Each answer goes to its own room, though another one is shown.
answers.answer = () => [204];
answers.dialog = (id, body) => {
  settle(id, body.dialog);
  return [204];
};
asked.length = 0;
run("state.view = 'Home'; cardsMoved = 0");
press(viewOf('homeView()'), 'Allow once');
await settled();
const sent = asked.filter(([, name]) => ['answer', 'dialog'].includes(name));
assert.deepEqual(JSON.parse(JSON.stringify(sent)), [
  [OFFICE, 'dialog', { dialog: { author: [2], sequence: 31 }, reply: { allow: true } }],
]);
const after = viewOf('homeView()').text;
assert.ok(!after.includes('The whole command') && after.includes('Allowed once here'), after);
answers.inbox = inbox;
world[OFFICE].waiting = [];

// A computer with one room does not list it. What waits there is still its own.
const known = answers.status;
answers.status = (id) => {
  const [code, reply] = known(id);
  Object.assign(reply.status, { rooms: [], roles: { order: [], leading: { state: 'away', ...away }, lead_asks: 'repair' } });
  return [code, reply];
};
answers.inbox = () => [200, { items: [{ room: HOME, room_name: 'home', what: { kind: 'leaderless', ...away } }], more: false }];
run('here.id = null');
await run('load()');
await settled();
const single = viewOf('homeView()').text;
assert.ok(single.includes('This room has no lead') && !single.includes('another room'), single);
Object.assign(answers, { status: known, inbox });
await run('load()');
await settled();

// An empty field for writing is one line on a small screen, until it is used.
const isResting = () => run("composer('docs@lap')").attributes.class.includes('resting');
context.innerWidth = 390;
run('talk.drafts.clear(); isWriting = false');
assert.ok(isResting());
run('isWriting = true');
assert.ok(!isResting());
run("isWriting = false; talk.drafts.set('docs@lap', { ...draftFor('docs@lap'), text: 'Hello' })");
assert.ok(!isResting());
run('talk.drafts.clear()');
context.innerWidth = 1280;
assert.ok(!isResting());

// The names of older versions still lead to their views.
for (const [old, now] of [['Overview', 'Agents'], ['Conversations', 'Messages'], ['Approvals', 'Home'], ['Transfers', 'Transfers']]) {
  run(`openView('${old}')`);
  assert.equal(run('state.view'), now);
  context.old = old;
  assert.ok(run('find({ purpose: "go", query: old })').some(({ view }) => view === now), old);
}
assert.deepEqual(run('TABS.map(([view]) => view).join()'), 'Home,Messages,Tasks,Machines,Rooms,Agents,Clipboard,Log,Settings');
context.innerWidth = 390;
assert.deepEqual(run('tabs().map(([view]) => view).join()'), 'Home,Messages,Tasks,Agents,More');
assert.equal(run("['Tasks', 'Rooms', 'Machines', 'Log', 'Transfers', 'Settings', 'Plane'].map(placeOfView).join()"), 'Tasks,More,More,More,More,More,More');
context.innerWidth = 1280;
assert.equal(run("tabOf('Transfers') + tabOf('Work')"), 'ClipboardAgents');

// So do places that they remembered: in the same tab at once, otherwise as what
// Home offers to continue.
const startWith = (kept, place) => {
  Object.assign(context, { sessionStorage: storage(), localStorage: storage() });
  context[kept].setItem('murmur-place', JSON.stringify(place));
  run("here.id = null; here.recent = []; here.left = null; here.elsewhere = new Map(); Object.assign(talk, newTalk()); state.view = 'Home'; recallPlace()");
  return [run('state.view'), run('here.id'), run('talk.selected'), run('here.left')];
};
const talks = { [OFFICE]: 'docs@lap', [HOME]: 'web@lap' };
const old = (view) => ({ view, room: HOME, talks });
assert.deepEqual(startWith('sessionStorage', old('Overview')), ['Agents', HOME, 'web@lap', null]);
assert.deepEqual(startWith('sessionStorage', old('Conversations')), ['Messages', HOME, 'web@lap', null]);
assert.deepEqual(startWith('sessionStorage', old('Approvals')), ['Home', HOME, 'web@lap', null]);
assert.deepEqual(startWith('localStorage', old('Transfers')), ['Home', HOME, 'web@lap', 'Transfers']);
assert.deepEqual(startWith('localStorage', old('Conversations')), ['Home', HOME, 'web@lap', null]);
assert.equal(run('JSON.stringify(here.recent.map(({ who }) => who))'), '["web@lap","docs@lap"]');
context.innerWidth = 1280;
await run('load()');
press(viewOf('homeView()'), 'Continue with web at home');
assert.deepEqual([run('state.view'), run('talk.selected')], ['Messages', 'web@lap']);
// Nothing damaged gets in.
startWith('localStorage', { view: 'constructor', room: '../x', talks: { y: 1 }, recent: [{ room: '../x', who: 'a@b' }, { room: HOME, who: 5 }] });
assert.deepEqual([run('state.view'), run('here.id'), run('here.recent.length')], ['Home', null, 0]);

// A link with a code from before 0.9 says what to do now, and sends nothing.
context.location.hash = `#pair=${'7'.repeat(32)}&name=ann`;
asked.length = 0;
run('takeOldCode()');
assert.ok(viewOf('welcomeView()').text.includes('a device needs no code any more'));
assert.equal(asked.length, 0);
run('welcome.failure = null');

// Nothing of any room stays on a device that has no access any more.
run('signOut()');
assert.deepEqual([run('inbox.items'), run('here.recent.length'), context.localStorage.kept.size], [null, 0, 0]);
process.exit(0);

// A plus next to each room starts an agent in that room, also in one that is not open.
Object.values(world).forEach((room) => { room.pin = null; room.open = true; });
vm.runInContext(`(() => { ${filesOf('src/more.rs').map((path) => fs.readFileSync(path, 'utf8')).join('\n')} })()`, context);
context.begun = [];
run('agentScript.made = { ...agentScript.made, openNewAgent: () => { begun.push([here.id, state.status.room]); } }; state.overlay = null');
const showIn = async (id) => {
  run(`switchRoom('${id}')`);
  await settled();
  assert.equal(run('here.id'), id);
};
await showIn(HOME);
press(viewOf('roomTitle()'), 'New agent in home');
run("openView('Rooms')");
press(viewOf('currentView()'), 'New agent in office');
// Not before the other room is there.
assert.equal(context.begun.length, 1);
await settled();
press(viewOf('currentView()'), 'New agent in office');
assert.equal(JSON.stringify(context.begun), JSON.stringify([[HOME, 'home'], [OFFICE, 'office'], [OFFICE, 'office']]));
// Going to another room by itself opens nothing.
await showIn(HOME);
assert.equal(context.begun.length, 3);
