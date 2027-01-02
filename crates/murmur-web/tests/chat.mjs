// A conversation: formats, what can be done with a message, search, days and new ones,
// drafts, and messages to subagents.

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
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(''); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
const stored = new Map();
const storage = { getItem: (name) => stored.get(name) ?? null, setItem: (name, value) => stored.set(name, value), removeItem: (name) => stored.delete(name) };
const ROOM = 'a'.repeat(32);
const agent = (name, more = {}) => ({ name, title: '', status: 'idle', folder: `/${name}`, activity: '', since: 1, policy: { policy: 'ask', source: 'default' }, ...more });
const desk = { id: [1], name: 'desk', online: true, is_this: true, facts: { version: '0.6.0', subagents: {}, turns: {} }, round_trip_micros: null, queued: 0, agents: [agent('api'), agent('web')] };
const status = {
  version: '0.6.0', room: 'home', pin_set: false, transfers: [], phones: [], questions: [], approvals: [], changes: [], removed_talks: [], humans: [], invitations: [], popups: 'simple', lead: null,
  machines: [desk], rooms: [{ id: ROOM, name: 'home', owner: null, is_own: true, is_shown: true, has_page: true, machines: 1, online: 1, waiting: 0, agents: [], pin_set: false }],
  tasks: [{ key: 'SHOP-12', title: 'Pay by card', project: 'SHOP', state: 'in_work', marks: [], worker: null, reviewer: null, since: 1, sent: true, seen: '' }],
};
const asked = [];
const replies = {
  status: () => [200, { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status }], inbox: () => [200, { items: [], more: false }],
  history: () => [200, context.given.items ? context.given.items.toReversed() : []],
};
const fetch = async (path, { body }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '').split('?')[0];
  if (body && name !== 'passes' && name !== 'asks/share' && name !== 'read') asked.push([name, JSON.parse(body)]);
  const [code, reply] = (replies[name] || (() => [200, null]))();
  return { status: code, ok: code < 300, headers: { get: () => null }, text: async () => JSON.stringify(reply) };
};
const context = vm.createContext({
  Node, URL, console, fetch, AbortSignal: {}, setInterval() {}, setTimeout: () => 0, clearTimeout,
  document: {
    hidden: false, activeElement: new Node(), addEventListener() {}, querySelector: () => null, querySelectorAll: () => [],
    createElement: (tag) => Object.assign(new Node(), { tag }), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: () => new Node(),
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
vm.runInContext(`${code(listed('src/assets.rs').slice(0, -1))}\nfunction draw() {}`, context);
vm.runInContext(`(() => { ${code(listed('src/chat.rs'))} })()`, context);
const run = (text) => vm.runInContext(text, context);

// The same formats as in the window, whose test reads this file as well.
for (const { text, blocks } of JSON.parse(fs.readFileSync('tests/formats.json', 'utf8'))) {
  context.given = text;
  assert.deepEqual(JSON.parse(run('JSON.stringify(chat.made.readText(given))')), blocks, text);
}

const NOW = Date.now();
const DAY = 24 * 60 * 60 * 1000;
const item = (n, from, text, more = {}) => ({
  id: { author: [1], sequence: n }, machine: 'desk', timestamp: { millis: NOW - (100 - n) * 1000, counter: 0 }, state: from === 'user' ? 'delivered' : null, reason: null, taken_back: false,
  event: { message: { from: from === 'user' ? 'user' : { agent: from }, to: { agent: 'api', machine: 'desk' }, machine: [1], group: null, text, attachments: [], reply_to: null, hops: 0 } }, ...more,
});
const answer = (n, text, to) => item(n, 'api', '', { state: null, event: { answer: { from: 'api', text, to: { author: [1], sequence: to }, group: null } } });
const aside = (n, state) => {
  const made = item(n, 'user', 'Look there too', { state });
  made.event = { to_subagent: { message: made.event.message, subagent: JSON.stringify({ id: 'x1', kind: 'Explore', task: 'Find it' }) } };
  return made;
};
const show = (items) => {
  context.given = { status, items };
  run(`Object.assign(state, { connection: 'online', phase: 'ready', view: 'Messages', status: given.status, overlay: null }); here.id = '${ROOM}'; restoreDrafts();
    forgetHistory(); absorb(null, given.items.toReversed(), 200); sortThreads(); talk.fresh = null; selectConversation('api@desk');`);
};
const list = () => run("isDrawing = false; h('div', null, chat.made.messageList('api@desk'), chat.made.findBar('api@desk'))");
const tagged = (tag, node = list()) => node.find((one) => one.tag === tag);
const press = (name, node = list()) => {
  const found = tagged('button', node).filter((one) => one.text === name || one.attributes['aria-label'] === name);
  assert.equal(found.length, 1, `${found.length} times ${name}`);
  assert.ok(found[0].onclick, `${name} cannot be used`);
  return found[0].onclick();
};
const settle = async () => { for (let i = 0; i < 100; i += 1) await null; };

// Nothing that an agent writes becomes a part of the page, and links say where they lead.
show([item(1, 'api', 'Ask <b>web@desk</b> or nobody@else about SHOP-12, SHOP-13: [your bank](https://evil.example/x)\n```js\nlet a = 1;\n```')]);
assert.match(list().text, /<b>web@desk<\/b>/);
assert.match(list().text, /your bank \(evil\.example\)/);
const [link] = tagged('a');
assert.deepEqual([link.attributes.href, link.attributes.rel, link.attributes.target], ['https://evil.example/x', 'noopener noreferrer', '_blank']);
const mentions = tagged('button').filter((one) => one.attributes.class?.startsWith('mention')).map((one) => one.text);
assert.deepEqual(mentions, ['web@desk', 'SHOP-12']);
run('copyText = (text) => { globalThis.copied = text; }');
press('Copy the code');
assert.equal(context.copied, 'let a = 1;');

// How far a message got, and what can be done about it.
show([item(1, 'user', 'Done?'), answer(2, 'Yes', 1), item(3, 'user', 'Waits', { state: 'received' }), item(4, 'user', 'Late', { state: 'expired' }), item(5, 'user', 'Gone', { state: 'expired', taken_back: true })]);
for (const word of ['Answered', 'Received', 'Not delivered in time', 'Taken back', 'YouDone?']) assert.ok(list().text.includes(word), `${word} in ${list().text}`);
press('Take back');
await settle();
assert.deepEqual(asked.at(-1), ['takeback', { messages: [{ author: [1], sequence: 3 }] }]);
await run("chat.made.withMarked('edit')");
await settle();
// The last that can be changed is the one that was taken back.
assert.equal(run("draftFor('api@desk').text"), 'Gone');
run("draftFor('api@desk').text = 'Better'; sendDraft('api@desk')");
assert.deepEqual(asked.at(-1), ['again', { messages: [{ author: [1], sequence: 5 }], text: 'Better' }]);
replies.again = () => [409, { code: 'message.arrived', message: 'm', why: 'w', fix: 'f' }];
run("draftFor('api@desk').sending = false; sendDraft('api@desk')");
await settle();
// It arrived before the change, so the text stays and is a message of its own.
assert.deepEqual(JSON.parse(run("JSON.stringify([draftFor('api@desk').text, draftFor('api@desk').edit])")), ['Better', null]);

// Others can say what they like, but only the Human's own messages can be changed.
show([item(1, 'web', 'Hello', { state: 'awaiting_approval' }), item(2, 'user', 'Theirs', { state: 'received', other_human: 'Ann' })]);
assert.equal(tagged('button').filter((one) => /Take back|Edit|Send again/.test(one.text)).length, 0);

// A subagent has other words, and one that ended can still be reached through its agent.
show([aside(1, 'ready'), aside(2, 'expired')]);
for (const word of ['To its subagent Explore “Find it”', 'Waits for its next tool use', 'It ended before this arrived']) assert.ok(list().text.includes(word), word);
press('Send through api');
await settle();
assert.deepEqual(asked.at(-1), ['tell', { agent: { agent: 'api', machine: 'desk' }, subagent: 'x1', text: 'Look there too', through: true }]);

// Days, and a line before what is new.
stored.clear();
run('forgetTalks()');
const old = item(1, 'api', 'From yesterday');
old.timestamp.millis = NOW - DAY;
show([old, item(2, 'api', 'Read'), item(3, 'api', 'New one'), item(4, 'user', 'Mine'), item(5, 'api', 'New two')]);
context.until = NOW - 97.5 * 1000;
run("keptHere().read['api@desk'] = until; talk.fresh = null");
const parts = list().kids[0].kids.map((kid) => kid.text);
assert.deepEqual([parts[0], parts[2]], ['Yesterday', 'Today']);
assert.equal(parts.indexOf('2 new'), 4, parts.join(' | '));
// It stays there until the conversation is left.
run("keptHere().read['api@desk'] = Date.now()");
assert.ok(list().text.includes('2 new'));

// Search goes over what is loaded, from the newest up.
run("talk.find = 'NEW'");
assert.deepEqual(tagged('mark').map((one) => one.text), ['New', 'New']);
assert.match(list().text, /2$/);
press('The one before (Enter)');
await settle();
assert.equal(run('talk.found'), '01.5');
press('The one before (Enter)');
await settle();
assert.equal(run('talk.found'), '01.3');
assert.match(list().text, /1 of 2/);

// An agent that stopped says why, and what helps. One that works says with what.
desk.agents[0] = agent('api', { status: 'working', activity: 'Bash: cargo test' });
show([old]);
assert.match(list().text, /Works: Bash: cargo test/);
desk.agents[0] = agent('api');
desk.facts.turns = { api: { end: { error: { kind: 'rate_limit' } }, at: NOW - 60000 } };
show([old]);
assert.match(list().text, /Stopped: limit reached.*When the limit ends, write to it to go on/);
desk.facts.turns = { api: { end: 'later', at: NOW } };
show([old]);
assert.doesNotMatch(list().text, /Stopped/);

// Why it does not answer, who waits, and that it answers again. Also if its machine is away.
const silent = { agent: { agent: 'api', machine: 'desk' }, cause: 'quiet', since: NOW - 60000, times: 3, what: 'Gives no sign', means: 'Nothing says why.', next: 'Look at its terminal.' };
const told = (one) => { run('state.status.no_answers = []').push(one); show([old]); };
told({ ...silent, waits: ['web@desk', 'you', 'docs@laptop', 'shop@laptop'] });
assert.match(list().text, /Gives no sign.*3 times/);
assert.match(list().text, /Nothing says why\. Messages wait for it from web@desk, you, docs@laptop and 1 more\. Look at its terminal\./);
desk.online = false;
told({ ...silent, cause: { machine: 'switched_off' }, what: 'desk was switched off' });
assert.match(list().text, /desk was switched off/);
desk.online = true;
told({ ...silent, over: NOW - 1000 });
assert.match(list().text, /Answers again.*Before: Gives no sign/);
desk.agents[0] = agent('api', { status: 'working', activity: 'Bash: cargo test' });
told({ ...silent, cause: 'works', what: 'Works on a long step', waits: ['you'] });
assert.match(list().text, /Works: Bash: cargo test.*Messages wait for it from you/);
desk.agents[0] = agent('api');
run('state.status.no_answers = []');

// A text that was not sent is there again after the page was closed.
run("talk.drafts.set('web@desk', { ...newDraft(), text: 'Half a thought' }); noteSeen(); Object.assign(talk, newTalk()); kept.rooms = {}; recallTalks(); restoreDrafts()");
assert.equal(run("draftFor('web@desk').text"), 'Half a thought');
run('forgetPlace()');
assert.equal(stored.has('murmur-talks'), false);

// Names while one writes.
run("talk.names = null; globalThis.field = { value: 'Ask @we', selectionStart: 7, selectionEnd: 7, focus() {}, setSelectionRange() {} }; chat.made.offerNames('api@desk', field)");
assert.deepEqual(JSON.parse(run('JSON.stringify(talk.names.offered.map(({ put }) => put))')), ['web@desk']);
run('isWriting = true');
assert.match(run("chat.made.namesOffered('api@desk', 'composer', () => {})").text, /web/);
run("chat.made.nameKey({ key: 'Enter', target: field, preventDefault() {}, stopPropagation() {} }, (text) => { globalThis.written = text; })");
assert.equal(context.written, 'Ask web@desk ');
run("field.value = 'See #pay'; field.selectionStart = field.selectionEnd = 8; chat.made.offerNames('api@desk', field)");
assert.equal(run('talk.names.offered[0].put'), '#SHOP-12');

console.log('a conversation shows its messages, and lets the Human act on them');
