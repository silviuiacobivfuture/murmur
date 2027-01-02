// What people ask each other for: agents to lend, and on the net a room or an agent. What
// others say of themselves is text and never taken as checked. The server is imitated.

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
  getAttribute(name) { return this.attributes[name]; }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  focus() {}
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join(' ').replace(/\s+/g, ' '); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const agent = (name) => ({ name, title: '', status: 'idle', folder: `/${name}`, activity: '', since: 1, policy: { policy: 'ask', source: 'default' } });
const machine = (n, name, human, agents, online = true) => ({ id: [n], name, online, is_this: n === 1, human, is_foreign: human !== 'ann', facts: null, round_trip_micros: null, queued: 0, agents });
const status = (chat, online = true) => ({
  version: '0.8.0', room: 'shop', pin_set: false, transfers: [], phones: [], questions: [], approvals: [], dialogs: [], changes: [], removed_talks: [], invitations: [], popups: 'simple', lead: null, password_set: true,
  humans: [{ name: 'ann', is_owner: true, is_you: true, machines: ['desk'] }, { name: 'bo', is_owner: false, is_you: false, machines: ['laptop'], chat }],
  machines: [machine(1, 'desk', 'ann', [agent('api')]), machine(2, 'laptop', 'bo', [], online)], rooms: [],
});
const id = (sequence, author = 2) => ({ author: [author], sequence });
const EVIL = '<img src=x onerror=alert(1)>';

let chat = { unread: 0, wrote_at: 5, last_at: 5, is_outdated: false, is_blocked: false };
let wishes = [];
const mine = { name: null, shown: false, asked: [], knocks: [], blocked: [] };
const cleo = { name: 'cleo', account: EVIL, address: '100.64.0.9:7700', machine: [9], rooms: [{ id: '09', name: 'garden', about: 'Plans', owner: 'cleo' }] };
let refused = null;
const asked = [];
const answers = {
  status: () => [200, { now: Date.now(), phone: null, unlocked: true, here: false, problems: [], status: status(chat) }],
  history: () => [200, []], inbox: () => [200, { items: [], more: false }],
  'asks/people': (sent) => {
    if (sent.ask === 'wishes') return [200, { reply: 'people', wishes }];
    if (sent.around === 'mine') return [200, { reply: 'people', around: { mine } }];
    if (sent.around === 'look') return [200, { reply: 'people', around: { found: { people: [cleo], silent: 2 } } }];
    asked.push(sent);
    return refused || [204];
  },
};
const fetch = async (path, { body }) => {
  const [, name] = /^\/api\/(?:[0-9a-f]{32}\/)?([\w/]+)/.exec(path);
  await new Promise((ok) => { setTimeout(ok, 2); });
  const [code, reply] = (answers[name] || (() => [204]))(body && JSON.parse(body));
  return { status: code, ok: code < 300, headers: { get: () => null }, text: async () => (reply ? JSON.stringify(reply) : '') };
};
const context = vm.createContext({
  Node, URL, console, fetch: counted(fetch), AbortSignal: {}, setInterval() {}, clearTimeout, structuredClone,
  document: {
    hidden: false, hasFocus: () => true, createElement: (tag) => Object.assign(new Node(), { tag }), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: () => new Node(), addEventListener() {},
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
run(`(() => { ${listed('src/chat.rs')} })()`);
run(`(() => { ${listed('src/share.rs')}\n globalThis.part = { loadWishes, wishes, wishLine, aroundPart, netCard, wishCard, askForAgent, lookAround }; })()`);

const settled = () => quiet(12);
const now = async (online = true) => {
  context.now_status = status(chat, online);
  run('applyStatus({ now: Date.now(), phone: null, unlocked: true, here: false, problems: [], status: now_status }); state.phase = "ready"; state.connection = "online"');
  await settled();
};
const draw = (code) => run(`h('div', null, ${code})`);
const has = (node, ...texts) => { for (const text of texts) assert.ok(node.text.includes(text), `${text} in ${node.text}`); };
const hasNot = (node, ...texts) => { for (const text of texts) assert.ok(!node.text.includes(text), `no ${text} in ${node.text}`); };
const buttons = (node) => node.find((one) => one.tag === 'button' || one.attributes.type === 'button');
const button = (node, label) => buttons(node).filter((one) => one.attributes['aria-label'] === label || one.text.trim() === label).at(-1) || assert.fail(`no button ${label} in ${node.text}`);
const press = (node, label) => button(node, label).onclick({ currentTarget: new Node() });
const field = (node, name) => node.find((one) => one.attributes.id === name)[0] || assert.fail(`no field ${name}`);
const write = (name, value) => field(sheet(), name).oninput({ target: { value } });
const sheet = () => draw('state.overlay.view(state.overlay)');
const isOff = (node, label) => button(node, label).attributes['aria-disabled'] === 'true';

await now();

// A wish for an agent shows its reason as text, and needs one.
wishes = [{ id: id(5), person: 'bo', is_yours: false, why: EVIL, at: Date.now(), state: 'waits', since: Date.now(), answer: '' }];
context.a_wish = wishes[0];
const wish = draw('part.wishCard(a_wish)');
has(wish, 'bo asks you for an agent', EVIL, 'Choose an agent', 'Say no');
assert.equal(wish.find((one) => one.tag === 'img').length, 0);
run('part.askForAgent("bo")');
assert.ok(isOff(sheet(), 'Ask'));
write('wish-why', 'to check my plan');
press(sheet(), 'Ask');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'ask_agent', of: 'bo', why: 'to check my plan', millis: null });

// The daemon names a lent agent in two parts.
wishes = [{ id: id(6), person: 'bo', is_yours: false, why: 'tests', at: Date.now(), state: 'lent', since: Date.now(), agent: { agent: 'api', machine: 'desk' }, level: 'view', answer: '' }];
run("state.status = { ...state.status }; part.loadWishes('')");
await settled();
context.lent_wish = run("part.wishes.rooms.get('').list[0]");
has(draw('part.wishLine(lent_wish)'), 'bo asked you for an agent', 'api@desk');
// Its end asks first, with the words of the other screen.
buttons(draw('part.wishLine(lent_wish)')).find((one) => /^\s*End$/m.test(one.text)).onclick({ currentTarget: new Node() });
has(sheet(), 'End the access of bo to api@desk?', 'It counts at once:', 'bo cannot write to api@desk any more', 'To have it again, ask for it again', 'End access now');
assert.ok(!asked.some((one) => one.ask === 'end'));
run('state.overlay = null');

// Nothing is shown to others before the Human read what they see.
draw('part.aroundPart()');
await settled();
const part = draw('part.aroundPart()');
has(part, 'People on my net can find me', 'Nobody sees you', 'Nobody sees it');
buttons(part).find((one) => (one.attributes['aria-label'] || '').startsWith('People on my net can find me')).onclick({ currentTarget: new Node() });
has(sheet(), 'They see no agent, no machine name and no message.');
assert.ok(!asked.some((one) => one.around));
press(sheet(), 'Show my name');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'around', around: 'find_me', name: 'ann' });

// To join needs a reason. What a room says of itself is text.
press(draw('part.aroundPart()'), 'Look for people and rooms');
await settled();
const found = draw('part.aroundPart()');
has(found, 'garden', 'Plans', EVIL, '2 other computers show nothing.');
assert.equal(found.find((one) => one.tag === 'img').length, 0);
press(found, 'Ask to join garden');
assert.ok(isOff(sheet(), 'Ask'));
write('wish-why', 'I do the tests');
press(sheet(), 'Ask');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'around', around: 'ask_join', address: cleo.address, machine: [9], room: cleo.rooms[0], name: 'ann', why: 'I do the tests' });

// The card says that nobody checked the name. A yes needs the password, each time.
context.a_knock = { knock: { id: id(7), name: 'bo', source: 'eve@shop.example', why: EVIL, at: Date.now() } };
const knock = () => draw('part.netCard(a_knock)');
has(knock(), 'bo asks to join this room', 'Nobody checked this name. The net says: eve@shop.example', EVIL);
press(knock(), 'Say yes');
assert.ok(isOff(sheet(), 'Let bo in'));
write('around-password', 'secret words');
refused = [409, { code: 'around.over', message: 'this request is over', why: 'w', fix: 'f' }];
press(sheet(), 'Let bo in');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'around', around: 'yes', knock: id(7), password: 'secret words' });
has(sheet(), 'this request is over');
assert.equal(field(sheet(), 'around-password').value || '', '');
refused = null;
run('state.overlay = null');
press(knock(), 'Say no');
press(sheet(), 'Say no');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'around', around: 'no', knock: id(7), why: '', block: false });

// Each answer has its words, and only a yes leads into the room.
for (const [now_, words, canEnter] of [
  ['waits', 'Waits for an answer', false], ['away', 'Not reachable now', false], ['refused', 'Refused', false], ['ready', 'You can enter the room', true], ['coming', 'enter your room', false],
  ['expired', 'Nobody answered in time', false], ['busy', 'They take no more requests now', false], ['name_taken', 'has your name', false], ['gone', 'do not offer this any more', false],
]) {
  context.an_answer = { asked: { id: 'a1', person: 'cleo', room: 'garden', is_agent: false, why: 'tests', at: 1, state: now_, since: 1 } };
  const card = draw('part.netCard(an_answer)');
  has(card, 'You asked to join garden', words);
  assert.equal(buttons(card).some((one) => one.text.includes('Enter the room')), canEnter);
}
