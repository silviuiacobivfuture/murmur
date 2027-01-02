// A room shared with another person: how an owner gives and ends access, and what a guest
// sees and can do at each level. The server is imitated: it notes what is asked.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { counted, quiet } from './quiet.mjs';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) {
    assert.ok(!name.startsWith('on'), `browsers block ${name} as an attribute`);
    this.attributes[name] = value;
  }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join(' ').replace(/\s+/g, ' '); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const HOME = 'a'.repeat(32);
const KEY = `shared ${HOME} ann`;
const id = (sequence) => ({ author: [2], sequence });
const failure = (code) => [409, { code, message: `it says ${code}`, why: 'w', fix: 'f' }];
const agent = (name) => ({ name, title: '', status: 'idle', folder: `/${name}`, activity: '', since: 1, policy: { policy: 'ask', source: 'default' } });
const machine = (n, name, human, agents) => ({ id: [n], name, online: true, is_this: n === 1, human, is_foreign: human !== 'bo' && n !== 1, facts: null, round_trip_micros: null, queued: 0, agents });
const person = (name, you, machines) => ({ name, is_owner: name === 'ann', is_you: name === you, machines });
const status = (you) => ({
  version: '0.8.0', room: 'shop', pin_set: false, transfers: [], phones: [], questions: [], approvals: [], dialogs: [], changes: [], removed_talks: [], invitations: [], popups: 'simple', lead: null, password_set: true,
  humans: [person('ann', you, ['desk', 'attic']), person('bo', you, ['laptop'])],
  machines: you === 'ann' ? [machine(1, 'desk', 'ann', [agent('api'), agent('docs')]), { ...machine(2, 'attic', 'ann', []), is_foreign: false }, { ...machine(3, 'laptop', 'bo', []), is_foreign: true }]
    : [machine(1, 'laptop', 'bo', []), machine(2, 'desk', 'ann', []), machine(3, 'attic', 'ann', [])],
  rooms: [{ id: HOME, name: 'shop', owner: 'ann', is_own: true, is_ready: true, is_shown: true, has_page: true, machines: 3, online: 3, waiting: 0, agents: [], pin_set: false }],
});

const entry = (sequence, event, more = {}) => ({ id: id(sequence), machine: 'desk', timestamp: { millis: Date.now() - 60000 * (100 - sequence), counter: 0 }, event, state: null, reason: null, ...more });
const message = (from, to, text, more = {}) => ({ message: { from: from ? { agent: from } : 'user', to: { agent: to, machine: 'desk' }, machine: [2], team: null, text, attachments: [], reply_to: null, hops: 0, ...more } });
const EVIL = '<img src=x onerror=alert(1)>';
const APPROVAL = entry(90, message('docs', 'api', `Put it on the server ${EVIL}`));
const QUESTION = entry(91, { question: { from: 'docs', text: 'Publish today?', why: 'It opens soon', options: ['Yes', 'No'] } });
const PERMISSION = entry(92, { dialog: { from: 'api', ask: { permission: { tool: 'Bash', detail: 'npm run release', is_cut: false } } } });
const CLAUDE = entry(93, { dialog: { from: 'docs', ask: { questions: [{ text: 'Which list?', header: 'Prices', several: false, options: [{ label: 'North', description: 'In francs' }, { label: 'South', description: 'In euros' }] }] } } });
const FILE = { hash: Array(32).fill(0xa2), name: 'README.md', size: 300, media_type: 'text/markdown' };
const OWN = entry(50, message(null, 'docs', 'Use the new list', { attachments: [FILE] }), { by_guest: 'bo' });
const view = (level, more = {}) => ({
  machine: 'desk', level, until: Date.now() + 2 * 3600000, now: Date.now(), agents: [{ name: 'api', title: '', status: 'working', activity: 'Tests', since: 1 }, { name: 'docs', title: '', status: 'idle', activity: '', since: 1 }],
  approvals: [APPROVAL], questions: [QUESTION], dialogs: [PERMISSION, CLAUDE], history: [OWN, entry(49, message(null, 'docs', 'From the owner'))], ...more,
});
const got = (level, more = {}) => ({ human: 'ann', level, machines: ['desk'], until: Date.now() + 2 * 3600000, trusted: [], ...more });
const borrowed = (level, how = { open: view(level) }, more = {}) => ({ given: [], got: [got(level, more)], views: [{ human: 'ann', machine: 'desk', state: how }] });

let told = { given: [], got: [] };
let guestSays = () => [200, { reply: 'share', answer: 'done' }];
let giveSays = () => [204];
let doneSays = () => [200, { reply: 'share', done: [] }];
const asked = [];
const answers = {
  status: () => [200, { now: Date.now(), phone: null, unlocked: true, here: false, problems: [], status: context.now_status }],
  history: () => [200, []], inbox: () => [200, { items: [], more: false }],
  'asks/share': (sent) => {
    if (sent.ask === 'show') return [200, { reply: 'share', state: structuredClone(told) }];
    if (sent.ask === 'done') return doneSays(sent.by);
    asked.push(sent);
    return sent.ask === 'guest' ? guestSays(sent.guest) : sent.ask === 'give' ? giveSays(sent) : [204];
  },
};
const later = () => new Promise((ok) => { setTimeout(ok, 2); });
const fetch = async (path, { body }) => {
  const [, name] = /^\/api\/(?:[0-9a-f]{32}\/)?([\w/]+)/.exec(path);
  await later();
  const [code, reply] = (answers[name] || (() => [204]))(body && JSON.parse(body));
  return { status: code, ok: code < 300, headers: { get: () => null }, text: async () => (reply ? JSON.stringify(reply) : '') };
};
const context = vm.createContext({
  Node, URL, console, fetch: counted(fetch), AbortSignal: {}, setInterval() {}, clearTimeout, structuredClone,
  document: {
    hidden: false, createElement: (tag) => Object.assign(new Node(), { tag }), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: () => new Node(), addEventListener() {},
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(), querySelector: () => ({}), activeElement: { nodeName: 'BODY' },
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', href: 'https://desk.example/', pathname: '/' },
  history: { state: null, pushState() {}, replaceState() {}, back() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
context.setTimeout = (then, millis = 0) => millis < 1000 && setTimeout(then, millis);
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n');
const run = (code) => vm.runInContext(code, context);
run(listed('src/assets.rs'));
context.document.getElementById = (name) => (['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
for (const file of ['inbox', 'more', 'inside', 'chat']) run(`(() => { ${listed(`src/${file}.rs`)} })()`);
// Some of its names are looked at here, and its last file gives the page what it needs.
run(`(() => { ${listed('src/share.rs')}\n globalThis.part = { cardKey, settleShares, openShared, openGive, giveRefusal, refusalWords, loadOlderShared }; })()`);

const settled = () => quiet(12);
const be = async (you) => {
  context.now_status = status(you);
  run('applyStatus({ now: Date.now(), phone: null, unlocked: true, here: false, problems: [], status: now_status }); state.phase = "ready"; state.connection = "online"; cardsMoved = 0; inbox.items = []');
  await settled();
};
const look = async (next) => {
  told = next;
  await run(`loadShare('${HOME}')`);
  run('cardsMoved = 0; restUntil = 0; turnedAt = 0');
};
const draw = (code) => run(`h('div', null, ${code})`);
const page = () => draw('currentView()');
const overlay = () => draw('overlayView(state.overlay)');
const has = (node, ...texts) => { for (const text of texts) assert.ok(node.text.includes(text), `${text} in ${node.text}`); };
const hasNot = (node, ...texts) => { for (const text of texts) assert.ok(!node.text.includes(text), `no ${text} in ${node.text}`); };
const isButton = (node) => node.tag === 'button' || node.attributes.type === 'button';
const buttons = (node) => node.find(isButton);
const button = (node, label) => buttons(node).filter((one) => one.attributes['aria-label'] === label || one.text.trim() === label).at(-1) || assert.fail(`no button ${label} in ${node.text}`);
const isOff = (node, label) => button(node, label).attributes['aria-disabled'] !== undefined;
const press = (node, label) => button(node, label).onclick({ currentTarget: new Node() });
const byId = (node, name) => node.find((one) => one.attributes.id === name)[0];
const type = (node, name, value) => byId(node, name).oninput({ target: { value } });
const tick = (name, checked = true) => byId(overlay(), name).onchange({ target: { checked } });
const fields = (node) => node.find((one) => ['textarea', 'input', 'select'].includes(one.tag));
const problems = () => JSON.parse(run('JSON.stringify(notices.problems.map(({ title, message }) => `${title}: ${message}`))'));
const plain = (value) => JSON.parse(JSON.stringify(value));
const open = (who = null) => run(`part.openShared(${JSON.stringify(KEY)}, ${JSON.stringify(who)})`);

// The owner. Nothing is shared at first, so nothing says that it is.
await be('ann');
await look({ given: [], got: [] });
assert.equal(run('sharedPart("ownerLine")'), null);
run("openRoom(); openedParts.add('room people')");
has(page(), 'Share this room', 'Own agents only', 'Give bo access');

press(page(), 'Share this room');
has(overlay(), 'Step 1 of 4', 'Who is it for?', 'bo', 'Somebody new');
assert.ok(isOff(overlay(), 'Next'));
tick('give-person-bo');
press(overlay(), 'Next');
// What gives the least is chosen, and no machine is.
has(overlay(), 'What may bo do?', 'View only', 'View and answer', 'Full access', 'Never: your other rooms', 'desk', 'attic');
hasNot(overlay(), 'laptop');
assert.ok(byId(overlay(), 'give-level-view').checked ?? byId(overlay(), 'give-level-view').attributes.checked !== undefined);
assert.ok(isOff(overlay(), 'Next'), 'no machine is ticked');
tick('give-machine-desk');
tick('give-level-full');
press(overlay(), 'Next');
has(overlay(), '1 hour', '8 hours', '7 days', 'Until I end it', 'These still ask you', 'Start an agent', 'It starts the way it ran before, also without questions if it ran so', 'Make a policy less strict', 'Remove an agent');
assert.equal(run('state.overlay.time'), 'hours');
// Another time is as clear as the usual ones, or nothing goes on.
tick('give-time-other');
assert.ok(isOff(overlay(), 'Next'), 'without a time it would have no end');
for (const [typed, wrong] of [['soon', true], ['0h', true], ['91d', true], ['90 min', false], ['3h', false]]) {
  type(overlay(), 'share-length', typed);
  assert.equal(Boolean(isOff(overlay(), 'Next')), wrong, typed);
}
tick('give-time-hours');
for (const danger of ['start_unasked', 'remove_agent']) tick(`give-asks-${danger}`, false);
has(overlay(), 'bo does this without you. It starts the way it ran before');
press(overlay(), 'Next');

// Full access is serious: the name has to be typed, and then the password.
const GIVE = 'Give bo full access for 8 hours';
has(overlay(), 'This is a high risk', 'Your agents work with your user account on desk', 'desk: 2 agents, folders /api, /docs', 'Type the name of the person: bo');
type(overlay(), 'give-password', 'p');
assert.ok(isOff(overlay(), GIVE));
type(overlay(), 'give-typed', 'ann');
assert.ok(isOff(overlay(), GIVE));
type(overlay(), 'give-typed', 'Bo');
assert.ok(!isOff(overlay(), GIVE));

// Each refusal keeps the sheet, says what to do, and never keeps the password.
const REFUSALS = {
  'pair.rejected': 'This is not your murmur password', 'proof.wrong_password': 'This is not your murmur password', 'pair.throttled': 'Too many wrong passwords',
  'login.password': 'murmur needs your password for this', 'password.none': 'You have no murmur password yet', 'password.behind': 'Your password changed on another machine',
  'share.no_such_guest': 'bo is not in this room any more', 'human.not_yours': 'One of these machines is not yours', 'machine.unknown': 'One of these machines left the room',
  'control.other': 'it says control.other',
};
for (const [code, words] of Object.entries(REFUSALS)) {
  giveSays = () => failure(code);
  type(overlay(), 'give-password', 'a secret');
  press(overlay(), GIVE);
  await settled();
  assert.ok(overlay().text.toLowerCase().includes(words.toLowerCase()), `${code}: ${words} in ${overlay().text}`);
  assert.equal(run('state.overlay.password'), '');
  assert.ok(isOff(overlay(), GIVE));
}
giveSays = () => [204];
type(overlay(), 'give-password', 'p');
asked.length = 0;
press(overlay(), GIVE);
await settled();
assert.equal(run('state.overlay'), null);
assert.deepEqual(asked, [{ ask: 'give', with: 'bo', level: 'full', machines: ['desk'], millis: 8 * 3600000, trusted: ['start_unasked', 'remove_agent'], password: 'p' }]);

// The warning fits the level, and only full access asks for the name.
for (const [level, serious, words, label] of [['answer', true, 'If bo allows a command, it runs there', 'Let bo view and answer for 8 hours'], ['view', false, 'bo can read all messages of these agents', 'Let bo view for 8 hours']]) {
  run("part.openGive('bo')");
  has(overlay(), 'Step 1 of 3');
  tick(`give-level-${level}`);
  tick('give-machine-desk');
  press(overlay(), 'Next');
  hasNot(overlay(), 'These still ask you');
  press(overlay(), 'Next');
  has(overlay(), words);
  assert.equal(overlay().text.includes('This is a high risk'), serious);
  assert.equal(byId(overlay(), 'give-typed'), undefined);
  assert.ok(button(overlay(), label).attributes.class.includes('grave') === serious);
  run('closeOverlay()');
}

// While it is shared, every view says so, with the time that is left and a way to end it.
await look({ given: [{ human: 'bo', level: 'full', machines: ['desk'], until: Date.now() + 7.5 * 3600000, trusted: [] }], got: [] });
for (const at of ['Home', 'Messages', 'Rooms']) {
  run(`openView('${at}')`);
  has(draw('sharedPart("ownerLine")'), 'bo has full access', 'left', 'End now');
}
run("openRoom(); openedParts.add('room people')");
has(page(), 'Full access, until', 'On desk', 'Change the access of bo', 'End the access of bo');
press(page(), 'Change the access of bo');
press(overlay(), 'Next');
has(overlay(), 'As it is now, until');
run('closeOverlay()');
asked.length = 0;
press(draw('sharedPart("ownerLine")'), 'End the access of bo');
has(overlay(), 'End the access of bo?', 'bo stays in the room', 'cannot be taken back');
press(overlay(), 'End access now');
await settled();
assert.deepEqual(asked, [{ ask: 'end', with: 'bo' }]);
// The time runs out here too, before the daemon says anything.
await look({ given: [{ human: 'bo', level: 'view', machines: ['desk'], until: Date.now() - 1, trusted: [] }], got: [] });
assert.equal(run('sharedPart("ownerLine")'), null);

// What bo did comes from the computer, newest first, and stays after the end of the access.
const ACTS = [
  [{ write: { agent: 'api', text: `Ship it ${EVIL}` } }, `Wrote to api: Ship it ${EVIL}`], [null, 'Something that only a newer murmur knows'],
  [{ decide: { message: id(1), allow: false } }, 'Denied a message'], [{ reply: { question: id(1), text: 'Yes' } }, 'Answered a question: Yes'],
  [{ dialog: { dialog: id(1), reply: { allow: true } } }, 'Allowed what Claude asked'], [{ dialog: { dialog: id(1), reply: { picks: [] } } }, 'Answered what Claude asked'],
  [{ start: { agent: 'api', unasked: true } }, 'Started api'], [{ stop: { agent: 'api' } }, 'Stopped api'], [{ rename: { agent: 'web', name: 'docs' } }, 'Renamed web to docs'],
  [{ policy: { agent: 'api', policy: 'auto' } }, `Set the policy of api to ${run("look('policy', 'auto').word")}`], [{ remove: { agent: 'old' } }, 'Removed old'], [{ sing: { agent: 'api' } }, 'Something that only a newer murmur knows'],
];
const people = async () => {
  run("shares.done.forEach((one) => { one.at = 0; }); openRoom(); openedParts.add('room people')");
  page();
  await settled();
  return page();
};
hasNot(await people(), 'What bo did');
doneSays = (by) => [200, { reply: 'share', done: by === 'bo' ? ACTS.map(([act], index) => ({ at: { millis: Date.now() - index * 60000, counter: 0 }, machine: 'desk', act })) : [] }];
has(await people(), 'What bo did', ACTS[0][1], ACTS[4][1]);
hasNot(page(), ACTS[5][1]);
press(page(), 'Show more of what bo did');
const told_ = page().text;
ACTS.reduce((from, [, words]) => {
  const at = told_.indexOf(words, from);
  assert.ok(at >= 0, `${words} in its place in ${told_}`);
  return at + 1;
}, told_.indexOf('What bo did'));
assert.ok(!buttons(page()).some((one) => one.text.includes('Removed old')), 'an agent that is gone is not opened');
buttons(page()).find((one) => one.text.includes('Renamed web')).onclick();
assert.equal(run('talk.selected'), 'docs@desk');
doneSays = () => failure('share.no_such_guest');
has(await people(), 'The newest may be missing: it says share.no_such_guest', ACTS[0][1]);

// A guest who can only view has nothing to press or to fill in, but to look at more.
await be('bo');
await look(borrowed('view'));
const LOOKS = /^(Back|Open .*|Save .*|Show .*)$/;
const offersNothing = (node, where) => {
  const all = buttons(node).map((one) => one.attributes['aria-label'] || one.text.trim()).filter((label) => !LOOKS.test(label));
  assert.deepEqual(all, [], where);
  assert.deepEqual(fields(node).map((one) => one.attributes.id), [], where);
};
open();
has(page(), 'Room of ann', 'You can only view', 'For ann, room shop', 'ann decides', 'npm run release', 'Which list?', 'Publish today?', 'You, for ann', EVIL);
offersNothing(page(), 'the room');
open('docs@desk');
has(page(), 'You can only view. ann writes, answers and decides.', 'Which list?');
offersNothing(page(), 'an agent');
const inbox = () => draw('sharedPart("inboxPart")');
run("openView('Home')");
has(inbox(), 'In shared rooms', 'For ann, room shop', 'ann decides');
offersNothing(inbox(), 'the Inbox');
assert.equal(run('shareScript.made.sharedCount()'), 0, 'nothing waits for who cannot answer');
has(draw('sharedPart("sharedRows", true)'), 'In shared rooms', 'Room of ann', 'You can only view', '4 waiting');

// Files are opened at each level, from the room that they belong to, and only to read.
run('globalThis.opened = null; viewerScript.made = { open: (...given) => { opened = given; } }');
open('docs@desk');
press(page(), 'Open README.md');
await settled();
assert.deepEqual(plain(run('opened')), [[{ ...FILE, room: HOME }], 0, { isFixed: true }]);
button(page(), 'Save README.md');

// View and answer: each kind is answered at the machine of the owner, and nobody writes.
await look(borrowed('answer'));
open();
hasNot(page(), 'ann decides');
assert.equal(run('shareScript.made.sharedCount()'), 4);
const sent = async (act) => {
  asked.length = 0;
  act();
  await settled();
  assert.equal(asked.length, 1, JSON.stringify(asked));
  const [{ ask, machine: where, guest }] = plain(asked);
  assert.deepEqual([ask, where], ['guest', 'desk']);
  // What was answered is there again for the next one.
  run(`cardsOf(${JSON.stringify(KEY)}).answered.clear(); cardsMoved = 0; restUntil = 0; turnedAt = 0`);
  return guest.act;
};
const cardOf = (one, node = page()) => byId(node, `card ${run(`idOf(${JSON.stringify(one.id)})`)}`) || assert.fail('no card');
assert.deepEqual(await sent(() => press(cardOf(APPROVAL), 'Allow')), { decide: { message: APPROVAL.id, allow: true } });
assert.deepEqual(await sent(() => press(cardOf(APPROVAL), 'Deny')), { decide: { message: APPROVAL.id, allow: false } });
assert.deepEqual(await sent(() => press(cardOf(QUESTION), 'Yes')), { reply: { question: QUESTION.id, text: 'Yes' } });
const permitted = await sent(() => buttons(cardOf(PERMISSION)).find((one) => one.text.includes('Allow once')).onclick());
assert.deepEqual(permitted.dialog.dialog, PERMISSION.id);
assert.equal(permitted.dialog.reply.allow, true);
cardOf(CLAUDE).find((one) => one.tag === 'input' && one.attributes.type === 'radio')[1].onchange({ target: { checked: true } });
const picked = await sent(() => buttons(cardOf(CLAUDE)).find((one) => one.text.includes('Send answer')).onclick());
assert.deepEqual(picked.dialog.dialog, CLAUDE.id);
assert.deepEqual(picked.dialog.reply.picks[0].options, [1]);
open('docs@desk');
has(page(), 'Only ann can write to this agent');
assert.equal(byId(page(), 'composer'), undefined);
assert.throws(() => button(page(), 'More for docs@desk'));

// The first answer counts. Who was later is told, and in plain words.
guestSays = () => failure('approval.already_decided');
run('notices.problems.length = 0');
open();
await sent(() => press(cardOf(APPROVAL), 'Allow'));
assert.match(problems().join(), /this was answered already/);

// Each refusal of the owner's machine, and the text is still there after it.
const noteOf = () => cardOf(QUESTION).find((one) => one.tag === 'input' || one.tag === 'textarea')[0];
for (const [refused, words] of [['no_access', /ann ended your access/], ['expired', /is over/], ['other_machine', /does not count on that machine/], [{ level: 'full' }, /needs “Full access”/]]) {
  guestSays = () => [200, { reply: 'share', answer: { refused } }];
  run('notices.problems.length = 0');
  noteOf().oninput({ target: { value: 'Tomorrow' } });
  await sent(() => press(cardOf(QUESTION), 'Answer'));
  assert.match(problems().join(), words);
  assert.match(problems().join(), /Your text is kept/);
  assert.equal(noteOf().value ?? noteOf().attributes.value, 'Tomorrow');
}
guestSays = () => [200, { reply: 'share', answer: 'done' }];
assert.deepEqual(await sent(() => press(cardOf(QUESTION), 'Answer')), { reply: { question: QUESTION.id, text: 'Tomorrow' } });
assert.equal(run('shares.drafts.size'), 0);

// The keys of a card: a letter goes to a button, and only Enter there would press it.
const pressed = (key, more = {}) => {
  const went = [];
  const at = (name) => ({ focus: () => went.push(name), click: () => went.push(`click ${name}`) });
  const card = { nodeName: 'DIV', focus: () => went.push('card'), querySelector: (what) => at(what), querySelectorAll: (what) => (what === '.offer input' ? more.offers || [] : [at('option 1'), at('option 2')]) };
  context.pressedKey = { key, currentTarget: card, target: more.target || card, preventDefault() {}, stopPropagation: () => went.push('stop') };
  run('part.cardKey(pressedKey)');
  return went;
};
assert.deepEqual(pressed('a'), ['stop', '[data-answer="yes"]']);
assert.deepEqual(pressed('d'), ['stop', '[data-answer="no"]']);
assert.deepEqual(pressed('2'), ['stop', 'option 2']);
assert.deepEqual(pressed('a', { target: { nodeName: 'TEXTAREA' } }), [], 'a letter in a field is a letter');
assert.deepEqual(pressed('Escape', { target: { nodeName: 'TEXTAREA' } }), ['stop', 'card']);

// Full access writes too, for the owner, and can do the most at an agent.
await look(borrowed('full'));
open('docs@desk');
type(page(), 'composer', 'Use the north list');
assert.deepEqual(await sent(() => press(page(), 'Send')), { write: { agent: 'docs', text: 'Use the north list' } });
assert.equal(run('shares.drafts.size'), 0);
const inMenu = (name) => {
  press(page(), 'More for docs@desk');
  const value = run(`state.menu.options.find(([, label]) => label === '${name}')[0]`);
  context.chosen = value;
  run('{ const menu = state.menu; closeMenu(); menu.choose(chosen); }');
};
inMenu('Stop');
assert.deepEqual(await sent(() => press(overlay(), 'Stop')), { stop: { agent: 'docs' } });
inMenu('Change the policy');
assert.deepEqual(await sent(() => buttons(overlay()).find((one) => one.text.includes(run("look('policy', 'auto').word"))).onclick()), { policy: { agent: 'docs', policy: 'auto' } });

// A start goes as the agent ran before. Who asks for it is told if the owner has to say yes.
const startOf = async (trusted) => {
  await look(borrowed('full', { open: view('full', { agents: [{ ...view('full').agents[1], status: 'offline' }] }) }, { trusted }));
  press(page(), 'More for docs@desk');
  const [, , about] = plain(run("state.menu.options.find(([, label]) => label === 'Start')"));
  run('closeMenu()');
  return about;
};
assert.match(await startOf([]), /ann must say yes first/);
assert.match(await startOf(['start_unasked']), /^The way it ran before, with its old conversation\.$/);
assert.deepEqual(await sent(() => inMenu('Start')), { start: { agent: 'docs', unasked: true } });
await look(borrowed('full'));

// What needs the owner is not done, and the page says for whom it waits.
guestSays = () => [200, { reply: 'share', answer: { asks_owner: 'remove_agent' } }];
inMenu('Remove from the room');
has(overlay(), 'ann must say yes first');
assert.deepEqual(await sent(() => press(overlay(), 'Ask the owner')), { remove: { agent: 'docs' } });
has(page(), 'Waits for ann', 'Remove docs@desk', 'only ann can allow this');
// Once the agent is gone, it waits no more.
await look(borrowed('full', { open: view('full', { agents: [view('full').agents[0]], dialogs: [], questions: [] }) }));
assert.equal(run('shares.waits.length'), 0);
guestSays = () => [200, { reply: 'share', answer: 'done' }];

// A machine that is away: all is still there, and nothing can be sent.
await look(borrowed('full'));
open('docs@desk');
type(page(), 'composer', 'Half a sentence');
await look(borrowed('full', 'away'));
has(page(), 'desk cannot be reached now', 'What you write here is kept');
assert.ok(isOff(page(), 'Send'));
assert.equal(byId(page(), 'composer').value ?? byId(page(), 'composer').attributes.value, 'Half a sentence');
hasNot(page(), 'This was not sent');

// Less access than before: what was typed has nowhere to go, and is not lost.
await look(borrowed('view'));
has(page(), 'This was not sent. Your text is kept here', 'Half a sentence', 'Copy the text');
await look(borrowed('full'));
hasNot(page(), 'This was not sent');

// The owner ends it while the guest types. The text stays until the guest lets it go.
await look({ given: [], got: [], views: [] });
has(page(), 'Access ended', 'ann ended your access', 'This was not sent. Your text is kept here', 'Message to docs@desk', 'Half a sentence');
assert.ok(isOff(page(), 'OK'));
assert.ok(run('shareScript.made.hasTyped()'));
run("openView('Home')");
has(inbox(), 'Access to the room of ann ended', 'Half a sentence');
open();
press(page(), 'Discard it');
press(page(), 'OK');
assert.equal(run('shares.known.size'), 0);

// The same while an answer to Claude is typed, and when the time is over.
await look(borrowed('answer'));
open();
const own = cardOf(CLAUDE).find((one) => one.tag === 'input' && one.attributes.type === 'radio').at(-1);
own.onchange({ target: { checked: true } });
cardOf(CLAUDE).find((one) => one.tag === 'textarea' || (one.tag === 'input' && one.attributes.type !== 'radio'))[0].oninput({ target: { value: 'The one for the west' } });
await look(borrowed('answer', 'ended', { until: Date.now() - 1000 }));
has(page(), 'The time that ann gave you is over', 'The one for the west');
press(page(), 'Discard it');
press(page(), 'OK');

// Older messages come from the other machine, before the oldest that is known.
const many = Array.from({ length: 50 }, (_, index) => entry(89 - index, message(null, 'docs', `Number ${index}`)));
await look(borrowed('view', { open: view('view', { history: many }) }));
open('docs@desk');
guestSays = () => [200, { reply: 'share', answer: { view: view('view', { history: [entry(1, message(null, 'docs', 'The very first'))] }) } }];
asked.length = 0;
press(page(), 'Show older messages');
await settled();
assert.deepEqual(plain(asked[0].guest), { look: { before: many.at(-1).timestamp } });
has(page(), 'The very first', 'This is the beginning.');

// Violet can be read on every ground, in light and in dark, and is like no other role.
const css = fs.readFileSync('page/style/theme.css', 'utf8');
const rgb = (hex) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));
const bright = (colour) => colour.map((part) => part / 255).map((part) => (part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4)).reduce((sum, part, at) => sum + part * [0.2126, 0.7152, 0.0722][at], 0);
const contrast = (a, b) => { const [low, high] = [bright(a), bright(b)].sort((x, y) => x - y); return (high + 0.05) / (low + 0.05); };
const mix = (top, under, share) => top.map((part, at) => part * share + under[at] * (1 - share));
for (const from of [':root {', ':root[data-theme="light"] {']) {
  const block = css.slice(css.indexOf(from)).split('}')[0];
  const colours = Object.fromEntries([...block.matchAll(/--([a-z-]+): (#[0-9a-f]{6});/g)].map(([, name, hex]) => [name, rgb(hex)]));
  for (const ground of ['page', 'side', 'card', 'raised', 'chosen']) assert.ok(contrast(colours.shared, colours[ground]) >= 4.5, `violet on ${ground} in ${from}`);
  assert.ok(contrast(colours.shared, mix(colours.shared, colours.page, 0.14)) >= 4.5, `violet on its own line in ${from}`);
  assert.ok(contrast(colours.bad, mix(colours.bad, colours.card, 0.12)) >= 4.5, `the serious warning in ${from}`);
  for (const role of ['human', 'guest', 'agent', 'accent', 'bad', 'warn', 'good']) assert.ok(Math.hypot(...colours.shared.map((part, at) => part - colours[role][at])) > 50, `violet and ${role} in ${from}`);
}
