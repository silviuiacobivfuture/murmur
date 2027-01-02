// What two agents write to each other, and what an agent does, in the chat of each.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  closest() { return null; }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(' '); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
const stored = new Map();
const storage = { getItem: (name) => stored.get(name) ?? null, setItem: (name, value) => stored.set(name, value), removeItem: (name) => stored.delete(name) };
const ROOM = 'a'.repeat(32);
const agent = (name, more = {}) => ({ name, title: '', status: 'working', folder: `/${name}`, activity: '', since: 1, policy: { policy: 'ask', source: 'default' }, ...more });
const machine = (n, name, agents, more = {}) => ({ id: [n], name, online: true, is_this: n === 1, facts: null, round_trip_micros: null, queued: 0, agents, ...more });
const status = {
  version: '0.9.0', room: 'home', pin_set: false, transfers: [], phones: [], questions: [], approvals: [], dialogs: [], changes: [], removed_talks: [], humans: [], invitations: [], popups: 'simple', lead: null, tasks: [],
  machines: [machine(1, 'desk', [agent('api'), agent('web')]), machine(3, 'annpc', [agent('docs')], { is_foreign: true, human: 'Ann' })],
  rooms: [{ id: ROOM, name: 'home', owner: null, is_own: true, is_shown: true, has_page: true, machines: 1, online: 1, waiting: 0, agents: [], pin_set: false }],
};
const context = vm.createContext({
  Node, URL, console, AbortController, fetch: () => new Promise(() => {}), AbortSignal: {}, setInterval() {}, setTimeout: () => 0, clearTimeout,
  document: {
    hidden: false, activeElement: new Node(), addEventListener() {}, querySelector: () => null, querySelectorAll: () => [],
    createElement: (tag) => Object.assign(new Node(), { tag }), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: (id) => (['pick', 'menu', 'overlay'].includes(id) ? new Node() : null),
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(), head: new Node(),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage, localStorage: storage, innerWidth: 1280,
});
context.window = context;
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const code = (paths) => paths.map((path) => fs.readFileSync(path, 'utf8')).join('\n');
// The last one starts the page, which needs a whole browser.
vm.runInContext(`${code(listed('src/assets.rs').slice(0, -1))}\nfunction draw() {}\nvar trail = [];`, context);
for (const file of ['src/chat.rs', 'src/work.rs']) vm.runInContext(`(() => { ${code(listed(file))} })()`, context);
const run = (text) => vm.runInContext(text, context);

const NOW = Date.now();
const MINUTE = 60 * 1000;
const item = (n, from, to, text, minutes) => ({
  id: { author: [1], sequence: n }, machine: 'desk', timestamp: { millis: NOW - minutes * MINUTE, counter: 0 }, state: 'delivered', reason: null, taken_back: false,
  event: { message: { from: from === 'user' ? 'user' : { agent: from }, to: { agent: to, machine: 'desk' }, machine: [1], group: null, text, attachments: [], reply_to: null, hops: 0 } },
});
const show = (items, who = 'api@desk', more = {}) => {
  context.given = { status: { ...status, ...more }, items: [...items].sort((a, b) => b.timestamp.millis - a.timestamp.millis) };
  run(`Object.assign(state, { connection: 'online', phase: 'ready', view: 'Messages', status: given.status, overlay: null }); here.id = '${ROOM}'; restoreDrafts();
    forgetHistory(); absorb(null, given.items, 200); sortThreads(); talk.selected = null; selectConversation('${who}');`);
};
const list = (who = 'api@desk') => run(`isDrawing = false; h('div', null, chat.made.messageList('${who}'))`);
const words = (node) => node.text.replace(/\s+/g, ' ');
const press = (name, node = list()) => {
  const [found] = node.find((one) => one.tag === 'button' && (words(one).includes(name) || (one.attributes['aria-label'] || '').includes(name)));
  assert.ok(found, `${name} in ${words(node)}`);
  found.onclick();
};
const boxes = (node) => node.find((one) => one.tag === 'article' && /\bbetween\b/.test(one.attributes.class || ''));

// Each of the two sees which way it went, and can go to the chat of the other.
show([item(1, 'user', 'api', 'Ask it.', 9), item(2, 'api', 'web', 'Which port is it?', 8), item(3, 'web', 'api', 'Port 8080.', 7)]);
let [sent, got, ...others] = boxes(list());
assert.equal(others.length, 0, 'what the Human wrote is not between agents');
assert.match(words(sent), /To another agent in home.*api.*to.*web.*Which port is it\?/);
assert.match(words(got), /From another agent in home.*web.*to.*api.*Port 8080\./);
press('See it in the chat of', sent);
assert.equal(run('talk.selected'), 'web@desk');
[sent, got] = boxes(list('web@desk'));
assert.match(words(sent), /From another agent.*Which port is it\?/);

// A long exchange is one line, which never hides what waits for the Human.
const many = Array.from({ length: 8 }, (_, n) => item(10 + n, n % 2 ? 'web' : 'api', n % 2 ? 'api' : 'web', `Word number ${n + 1}.`, 60 - n));
const asks = { ...item(30, 'web', 'api', 'May I change the port?', 20), state: 'awaiting_approval' };
show([...many, asks], 'api@desk', { approvals: [asks] });
assert.match(words(list()), /6 earlier messages with/);
assert.ok(!words(list()).includes('Word number 6.') && words(list()).includes('Word number 7.'));
assert.ok(words(list()).includes('May I change the port?'));
press('6 earlier messages with');
assert.ok(words(list()).includes('Word number 1.'));
press('6 earlier messages with');
assert.ok(!words(list()).includes('Word number 1.'));

// The steps of the agent stand between the messages, in their order.
let line = 0;
const entry = (actor, kind, text, more = {}) => {
  line += 1;
  return { cursor: `c${line}`, block: 0, at: NOW - 5 * MINUTE + line, actor, kind, name: '', text, size: text.length, is_cut: false, failed: false, sensitive: false, call: null, subagent: null, ...more };
};
const used = (call, name, input, more = {}) => [entry('agent', 'tool', input, { name, call }), entry('agent', 'result', 'fine', { call, ...more })];
const asked = [];
context.serve = (path, body) => {
  asked.push(path);
  const answer = path === 'work' && body.at === 'newest' && context.answer;
  return answer ? Promise.resolve(answer) : new Promise(() => {});
};
run('call = serve');
// What was asked before this, nobody answers: two drawings without the chat end it.
run('workScript.made.tendChat(); workScript.made.tendChat()');
const settle = async () => { for (let n = 0; n < 10; n += 1) await Promise.resolve(); };
const edit = 'file_path: src/routes.rs\nnew_string:\none\ntwo\nold_string: one';
const secret = 'file_path: src/key.rs\nnew_string: abc\nold_string: x';
context.answer = { older: 'c0', newer: 'end', state: 'ok', skipped: 0, entries: [
  ...used('a', 'Read', 'file_path: src/a.rs'), ...used('b', 'Read', 'file_path: src/b.rs'), ...used('e', 'Edit', edit),
  ...used('m', 'mcp__plugin_murmur_murmur__send', 'text: Which port is it?\nto: web@desk\nwhy: x'),
  ...used('f', 'Bash', 'command: cargo clippy', { failed: true }),
  entry('agent', 'tool', secret, { name: 'Edit', call: 's', sensitive: true }), entry('agent', 'result', 'fine', { call: 's' }),
  entry('agent', 'text', 'I look at the tests now.'), entry('agent', 'text', 'Port 8080.'),
  entry('agent', 'tool', 'command: cargo test', { name: 'Bash', call: 'last' }),
] };
const chatOf = async (more) => {
  show([item(1, 'user', 'api', 'Go.', 9), item(3, 'web', 'api', 'Port 8080.', 7), item(4, 'user', 'api', 'Thanks.', 1)], 'api@desk', more);
  list();
  await settle();
  return words(list());
};
let said = await chatOf();
assert.match(said, /Go\..*Load earlier steps.*Read 2 files.*Changed src\/routes\.rs, \+1 −0.*Ran cargo clippy Failed.*I look at the tests now\..*Ran cargo test Running.*Thanks\./);
assert.equal(said.match(/Port 8080\./g).length, 1, 'what is a message already is not said twice');
assert.ok(!said.includes('Sent a message'), 'the message itself is in the chat');
assert.ok(!said.includes('key.rs') && !said.includes('abc'));
press('Changed src/routes.rs');
assert.match(words(list()), /What changed.*New: two.*Input for Edit/);

// One that waits for the Human says so.
const dialog = { id: { author: [1], sequence: 90 }, machine: 'desk', timestamp: { millis: NOW, counter: 0 }, event: { dialog: { from: 'api', ask: { permission: { tool: 'Bash', detail: 'cargo test', is_cut: false } } } } };
said = await chatOf({ dialogs: [dialog] });
assert.match(said, /Ran cargo test Waits for your yes/);

// What cannot be seen is said in its place, and nobody is asked for it.
asked.length = 0;
show([item(5, 'user', 'docs', 'Hi.', 3)].map((one) => ({ ...one, event: { message: { ...one.event.message, to: { agent: 'docs', machine: 'annpc' }, machine: [3] } } })), 'docs@annpc');
assert.match(words(list('docs@annpc')), /Only Ann can see what this agent does/);
assert.ok(!asked.includes('work'));
