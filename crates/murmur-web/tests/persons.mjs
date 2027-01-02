// Chats with other people: they have a place of their own, are never taken for agents,
// and what is written goes to the person and nowhere else. The server is imitated.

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
const line = (sequence, isYours, text, more = {}) => ({ id: id(sequence, isYours ? 1 : 2), at: { millis: Date.now() - 1000, counter: sequence }, is_yours: isYours, machine: isYours ? 'desk' : 'laptop', text, attachments: [], reply_to: null, state: 'arrived', ...more });

let lines = [line(3, true, 'Yes'), line(2, false, `Lunch? ${EVIL}`)];
let chat = { unread: 1, wrote_at: 5, last_at: 5, is_outdated: false, is_blocked: false };
let personSays = () => [200, { reply: 'people', written: { id: id(9, 1) } }];
const asked = [];
const answers = {
  status: () => [200, { now: Date.now(), phone: null, unlocked: true, here: false, problems: [], status: status(chat) }],
  history: () => [200, []], inbox: () => [200, { items: [], more: false }],
  'asks/people': (sent) => {
    if (sent.ask !== 'talk') asked.push(sent);
    return sent.ask === 'talk' ? [200, { reply: 'people', talk: { lines, more: false } }] : [204];
  },
  person: (sent) => {
    asked.push(sent);
    return personSays();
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
  history: { state: null, pushState() {}, replaceState() {}, back() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280, innerHeight: 800,
});
context.window = context;
context.setTimeout = (then, millis = 0) => millis < 1000 && setTimeout(then, millis);
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n');
const run = (code) => vm.runInContext(code, context);
run(listed('src/assets.rs'));
context.document.getElementById = (name) => (['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
run(`(() => { ${listed('src/chat.rs')} })()`);
run(`(() => { ${listed('src/persons.rs')}\n globalThis.part = { persons, openPerson, seePerson, loadTalk, draftOfPerson, personRows }; })()`);

const settled = () => quiet(12);
const now = async (online = true) => {
  context.now_status = status(chat, online);
  run('applyStatus({ now: Date.now(), phone: null, unlocked: true, here: false, problems: [], status: now_status }); state.phase = "ready"; state.connection = "online"');
  await settled();
};
const draw = (code) => run(`h('div', null, ${code})`);
const page = () => draw('currentView()');
const has = (node, ...texts) => { for (const text of texts) assert.ok(node.text.includes(text), `${text} in ${node.text}`); };
const hasNot = (node, ...texts) => { for (const text of texts) assert.ok(!node.text.includes(text), `no ${text} in ${node.text}`); };
const buttons = (node) => node.find((one) => one.tag === 'button' || one.attributes.type === 'button');
const button = (node, label) => buttons(node).filter((one) => one.attributes['aria-label'] === label || one.text.trim() === label).at(-1) || assert.fail(`no button ${label} in ${node.text}`);
const press = (node, label) => button(node, label).onclick({ currentTarget: new Node() });
const field = (node) => node.find((one) => one.attributes.id === 'composer')[0];

// People stand under a heading of their own.
await now();
run('openView("Messages")');
has(page(), 'People', 'bo, a person', '1 new');
run('part.openPerson("bo")');
page();
await settled();
const shown = page();
has(shown, 'bo is a person. Only you two see this chat. No agent gets it.', 'Lunch?', EVIL, 'Delivered', 'Write to bo, a person');
hasNot(shown, 'Let agents work together');
assert.equal(shown.find((one) => one.tag === 'img').length, 0);

// What is written goes to the person. The text stays if it fails.
field(page()).oninput({ target: { value: 'At ten' } });
personSays = () => [409, { code: 'human.unknown', message: 'nobody here is called bo', why: 'w', fix: 'f' }];
press(page(), 'Send');
await settled();
assert.equal(run('talk.drafts.get(part.draftOfPerson("bo")).text'), 'At ten');
personSays = () => [200, { reply: 'people', written: { id: id(9, 1) } }];
press(page(), 'Send');
await settled();
assert.deepEqual(asked.at(-1), { to: 'bo', text: 'At ten', reply_to: null, files: [] });
assert.equal(run('talk.drafts.has(part.draftOfPerson("bo"))'), false);

// Each state has its words.
for (const [next, online, ...words] of [
  [{}, false, 'Not reachable', 'A message waits'],
  [{ is_outdated: true }, true, 'Needs an update', 'after they update murmur'],
  [{ is_blocked: true }, true, 'Blocked by you', 'Take messages again'],
]) {
  chat = { unread: 0, wrote_at: 5, last_at: 5, is_outdated: false, is_blocked: false, ...next };
  await now(online);
  has(page(), ...words);
}
press(page(), 'Take messages again');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'block', who: 'bo', blocked: false });

// Nobody is told that it was read while the page is not looked at.
chat = { unread: 1, wrote_at: 8, last_at: 8, is_outdated: false, is_blocked: false };
context.document.hidden = true;
await now();
run('part.seePerson(state.status.humans[1])');
assert.ok(!asked.some((one) => one.ask === 'seen'));
