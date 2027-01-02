// The way of a phone from the page of one machine to that of another. The
// machines are imitated: `net` says what each of them answers.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) {
    Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } });
  }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  addEventListener() {}
  cloneNode() { return this; }
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join(' '); }
}
const listed = [...fs.readFileSync('src/assets.rs', 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
assert.equal(listed.pop(), 'page/start.js');
const source = listed.map((path) => fs.readFileSync(path, 'utf8')).join('\n');

const DESK = 'http://100.64.0.1:47801/';
const LAPTOP = 'http://100.64.0.2:47801/';
const [CODE, MARK, SEAL] = ['c'.repeat(64), `${'1'.repeat(32)}${'2'.repeat(32)}`, '6'.repeat(64)];
const wait = (ms) => new Promise((ok) => { setTimeout(ok, ms); });

// By address: what a machine says, or nothing while it is down.
const net = new Map();
const kept = new Map();

// A browser that opens an address. What it kept belongs to the origin.
function open(address) {
  const { origin, hash } = new URL(address);
  if (!kept.has(origin)) kept.set(origin, new Map());
  const store = kept.get(origin);
  const page = { asked: [], went: null, reloads: 0 };
  const storage = (map) => ({ getItem: (key) => map.get(key) ?? null, setItem: (key, value) => map.set(key, value), removeItem: (key) => map.delete(key) });
  const context = vm.createContext({
    Node, URL, console, AbortSignal: {}, setInterval() {}, clearTimeout,
    // Everything that waits does so a hundred times shorter.
    setTimeout: (action, ms) => setTimeout(action, ms / 100),
    fetch: async (path, { body, credentials }) => {
      const url = new URL(path, origin);
      page.asked.push({ url: url.href, body, credentials });
      const answer = net.get(url.origin);
      if (!answer) throw new TypeError('Failed to fetch');
      const [status, reply, version] = answer(url, body && JSON.parse(body));
      return { status, ok: status < 300, headers: new Map([['x-murmur-page', version || 'aa']]), text: async () => (reply ? JSON.stringify(reply) : '') };
    },
    document: {
      hidden: false, createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
      getElementById: () => new Node(), addEventListener() {}, documentElement: { dataset: {} },
      querySelector: () => ({ src: `${origin}/page.js?v=aa` }),
    },
    matchMedia: () => ({ matches: false, addEventListener() {} }),
    addEventListener() {}, draw() {}, EventSource: class { close() {} },
    navigator: { platform: 'Linux', userAgent: 'Mozilla/5.0 (X11; Linux x86_64)' },
    location: { hash, href: address, replace: (to) => { page.went ??= to; }, reload: () => { page.reloads += 1; } },
    history: { state: null, pushState() {}, replaceState() { context.location.hash = ''; } },
    sessionStorage: storage(new Map()), localStorage: storage(store), innerWidth: 390,
  });
  context.window = context;
  vm.runInContext(source, context);
  page.run = (code) => vm.runInContext(code, context);
  page.places = () => JSON.parse(store.get('murmur-places') || '{}').list || [];
  page.notice = () => page.run("h('div', null, awayNotice())").text;
  // As start.js does it.
  page.run('recallPlaces(); takeOldCode(); takePass()');
  page.started = page.run('reconnect()');
  return page;
}

const machine = (name, isThis, url) => ({
  id: [name.length], name, online: true, is_this: isThis, agents: [], facts: { roles: { able: true, page_url: url } },
});
const page = {
  on: true, machine: 'desk', is_here: true, since: 1, picked: null, new: [],
  machines: [['desk', DESK], ['laptop', LAPTOP]].map(([name, url]) => ({ name, url, is_this: name === 'desk', online: true, able: true, never: false })),
};
const statusOf = (name) => ({
  now: Date.now(), phone: 'pixel', unlocked: false, problems: [],
  status: {
    room: 'home', machines: [machine('desk', name === 'desk', DESK), machine('laptop', name === 'laptop', LAPTOP)],
    approvals: [], questions: [], transfers: [], phones: ['pixel'], rooms: [], humans: [], visits: [], roles: { page }, web: DESK,
  },
});
const pass = { machine: 'laptop', url: LAPTOP, code: CODE, mark: MARK, seal: SEAL };
const serves = (name, passes = [], more = {}) => (url, body) => {
  const path = url.pathname;
  if (path in more) return more[path](url, body);
  if (path === '/api/status') return [200, statusOf(name)];
  if (path === '/api/passes') return [200, passes];
  return [200, { items: [], more: false }];
};
const answersPass = { '/api/here': (url) => (url.search === `?pass=${MARK.slice(0, 32)}` ? [200, { seal: SEAL, good: true }] : [404, {}]) };

// While the page is open, the phone gets a pass and keeps it.
net.set(new URL(DESK).origin, serves('desk', [pass]));
let phone = open(DESK);
await phone.started;
await wait(20);
assert.deepEqual(phone.asked.find(({ url }) => url.endsWith('/passes')).body, '{"held":[]}');
assert.equal(phone.places()[0].code, CODE);
assert.equal(phone.run('places.here'), 'desk');
assert.ok(phone.run("h('div', null, addressLines())").text.includes(LAPTOP));

// It is asked for again only when other machines may serve the page.
await phone.run('load()');
await wait(20);
assert.equal(phone.asked.filter(({ url }) => url.endsWith('/passes')).length, 1);

// The computer dies and nobody has taken over yet: it says so and stays.
net.clear();
await phone.run('load()');
await wait(20);
assert.match(phone.notice(), /desk does not answer/);
assert.ok(!phone.notice().includes('serves the page now'));
assert.ok(phone.notice().includes('Open laptop'));
assert.equal(phone.went, null);

// Somebody else has the address of laptop now, and knows what the real one would
// say at another address: no code is sent there.
net.set(new URL(LAPTOP).origin, () => [200, { seal: MARK.slice(32), good: true }]);
await phone.run('seek()');
await wait(60);
assert.equal(phone.went, null);
const probes = phone.asked.filter(({ url }) => url.startsWith(LAPTOP));
assert.ok(probes.length > 0 && probes.every(({ url, credentials, body }) => !url.includes(CODE) && !url.includes(MARK) && credentials === 'omit' && !body));

// The Human may insist, but the code stays here.
await phone.run('tryPlace(places.list[0])');
assert.equal(phone.went, null);
assert.match(phone.notice(), /Open laptop anyway/);
await phone.run('tryPlace(places.list[0])');
assert.equal(phone.went, `${LAPTOP}#away=desk`);
assert.equal(phone.places()[0].used, false);

// The phone was closed. The browser opens the page of the dead machine from what
// it kept, and laptop has taken over.
net.set(new URL(LAPTOP).origin, serves('laptop', [], answersPass));
phone = open(DESK);
await wait(20);
assert.match(phone.notice(), /desk does not answer\. laptop serves the page now/);
await wait(60);
assert.equal(phone.went, `${LAPTOP}#pass=${CODE}&away=desk`);
assert.equal(phone.places()[0].used, true);

// There the pass is used once, and leaves the address before anything else.
let entered = 0;
net.set(new URL(LAPTOP).origin, serves('laptop', [], { ...answersPass, '/api/enter': (_, { pass: code }) => { entered += 1; assert.equal(code, CODE); return [200, { name: 'pixel' }]; } }));
const second = open(phone.went);
assert.equal(second.run('location.hash'), '');
await second.started;
assert.equal(entered, 1);
assert.equal(second.run('notices.done.text'), 'desk does not answer. laptop serves the page now');
await second.run('reconnect()');
assert.equal(entered, 1);

// The old address leads there again later. The phone has a cookie by then, so it
// goes without a code.
net.set(new URL(LAPTOP).origin, serves('laptop', [], { '/api/here': () => [200, { seal: SEAL, good: false }] }));
phone = open(DESK);
await wait(80);
assert.equal(phone.went, `${LAPTOP}#away=desk`);

// desk is back, and only leads to laptop. It gives a new pass for the used one.
const other = { ...pass, code: 'd'.repeat(64), mark: '4'.repeat(64), seal: '5'.repeat(64) };
const moved = { code: 'page.elsewhere', message: 'laptop serves the page', why: 'x', fix: 'y', machine: 'laptop', url: LAPTOP };
net.set(new URL(DESK).origin, (url) => (url.pathname === '/api/passes' ? [200, [other]] : [409, moved]));
net.set(new URL(LAPTOP).origin, serves('laptop', [], { '/api/here': () => [200, { seal: '5'.repeat(64), good: true }] }));
phone = open(DESK);
await wait(20);
assert.match(phone.notice(), /laptop serves the page now/);
await wait(60);
assert.equal(phone.went, `${LAPTOP}#pass=${other.code}&moved=desk`);

// What was written and the place go along with the pass, and arrive there.
const ROOM = 'a'.repeat(32);
phone = open(DESK);
phone.run(`kept.rooms['${ROOM}'] = { since: 1, read: { 'api@desk': 5 }, drafts: { 'api@desk': 'Hello & goodbye #1' } }; noted = JSON.stringify({ view: 'Messages', room: '${ROOM}', talks: { '${ROOM}': 'api@desk' }, recent: [] })`);
await wait(80);
assert.match(phone.went, new RegExp(`^${LAPTOP}#pass=${other.code}&with=[^&#]+&moved=desk$`));
net.set(new URL(LAPTOP).origin, serves('laptop', [], { '/api/enter': () => [200, { name: 'pixel' }] }));
let there = open(phone.went);
assert.equal(there.run('location.hash'), '');
await there.started;
assert.equal(there.run(`kept.rooms['${ROOM}'].drafts['api@desk']`), 'Hello & goodbye #1');
assert.deepEqual([there.run('state.view'), there.run('here.id'), there.run('talk.selected')], ['Messages', ROOM, 'api@desk']);

// A link of somebody else puts nothing there: without a good pass it is thrown away.
const planted = encodeURIComponent(JSON.stringify({ place: null, rooms: { [ROOM]: { drafts: { 'api@desk': 'rm -rf' } } }, free: 'x' }));
kept.clear();
net.set(new URL(LAPTOP).origin, serves('laptop', [], { '/api/enter': () => [403, { code: 'web.bad_pass', message: 'x', why: 'x', fix: 'x' }] }));
for (const hash of [`#pass=${'0'.repeat(64)}&with=${planted}&moved=desk`, `#&with=${planted}&moved=desk`, `#with=${planted}`]) {
  there = open(`${LAPTOP}${hash}`);
  await there.started;
  assert.deepEqual(Object.values(JSON.parse(there.run('JSON.stringify(kept.rooms)'))).flatMap(({ drafts }) => Object.keys(drafts)), [], hash);
  assert.equal(there.run('unaddressed.draft'), null);
}

// A file cannot go along, so the Human decides.
net.set(new URL(LAPTOP).origin, serves('laptop', [], { '/api/here': () => [200, { seal: '5'.repeat(64), good: true }] }));
phone = open(DESK);
phone.run("talk.drafts.set('api@desk', { ...draftFor('api@desk'), text: 'Hello', files: [{ name: 'a' }] })");
await wait(80);
assert.equal(phone.went, null);
assert.ok(phone.notice().includes('is not sent yet'));

// No machine serves it. The page says why, and stays.
net.set(new URL(DESK).origin, () => [409, { code: 'page.elsewhere', message: 'x', why: 'no machine that may serve the page is on', fix: 'y', machine: null, url: null }]);
net.delete(new URL(LAPTOP).origin);
phone = open(DESK);
await wait(80);
assert.equal(phone.went, null);
assert.match(phone.notice(), /No machine serves the page now[^]*No machine that may serve the page is on/);

// Nobody is signed in on this device. It still gets to the sign-in of the other machine.
kept.clear();
net.set(new URL(DESK).origin, () => [409, moved]);
phone = open(DESK);
await wait(80);
assert.equal(phone.went, LAPTOP);

// The password signs in. A wrong one is not kept, and a pause is counted down.
const answersIn = [
  [409, { code: 'pair.rejected', message: 'that is not the password', why: 'x', fix: 'x' }],
  [409, { code: 'page.pause', message: 'too many wrong passwords', why: 'the next one is compared in 30 seconds', fix: 'wait' }],
  [200, { name: 'pixel' }],
];
net.set(new URL(DESK).origin, (url) => (url.pathname === '/api/signin' ? answersIn.shift() : [401, { code: 'web.signed_out', message: 'x', why: 'x', fix: 'x' }]));
phone = open(DESK);
await phone.started;
const form = () => phone.run("h('div', null, welcomeView())").text;
assert.match(form(), /Sign in to murmur/);
await phone.run("welcome.password = 'a guess'; signIn()");
assert.ok(form().includes('that is not the password'));
assert.equal(phone.run('welcome.password'), '');
await phone.run("welcome.password = 'a guess'; signIn()");
assert.match(form(), /Wait (30|29) s/);
const before = phone.asked.length;
await phone.run("welcome.password = 'another'; signIn()");
assert.equal(phone.asked.length, before, 'nothing is sent during the pause');
await phone.run("welcome.until = 0; welcome.password = 'the right one'; signIn()");
const typed = phone.asked.filter(({ url }) => url.endsWith('/signin')).at(-1);
assert.deepEqual(JSON.parse(typed.body), { password: 'the right one', name: 'linux' });
assert.ok(phone.asked.every(({ url }) => !url.includes('right')));
assert.ok(!JSON.stringify([...kept.values()].map((store) => [...store])).includes('right one'));

// It answers, but has too much to do. That is not a reason to go.
net.set(new URL(DESK).origin, () => [503, { code: 'web.busy', message: 'too many connections', why: 'x', fix: 'x' }]);
phone = open(DESK);
await wait(80);
assert.deepEqual([phone.run('awayNotice()'), phone.went], [null, null]);

// A phone that was ended forgets every way in.
net.set(new URL(DESK).origin, () => [401, { code: 'web.signed_out', message: 'x', why: 'x', fix: 'x' }]);
phone = open(DESK);
await wait(80);
assert.equal(phone.run('state.phase'), 'outside');
assert.deepEqual([phone.places(), phone.went], [[], null]);

// A refused pass is explained to a device that cannot get in otherwise.
net.set(new URL(LAPTOP).origin, (url) => (url.pathname === '/api/enter'
  ? [403, { code: 'web.bad_pass', message: 'this device could not get in with its pass', why: 'x', fix: 'x' }] : [401, { code: 'web.signed_out', message: 'x', why: 'x', fix: 'x' }]));
phone = open(`${LAPTOP}#pass=${CODE}&away=desk`);
await phone.started;
assert.ok(phone.run("h('div', null, welcomeView())").text.includes('could not get in with its pass'));

// An old page that the browser kept loads the new one, once.
net.set(new URL(DESK).origin, (url) => [...serves('desk')(url), 'bb'].slice(0, 3));
phone = open(DESK);
await phone.started;
await phone.run('load()');
assert.equal(phone.reloads, 1);

// Nothing that was kept or sent can become another kind of link.
for (const url of ['javascript:alert(1)', 'https://100.64.0.2/x', 'http://a/x', 'http://a b/', 'http://a@b/']) {
  assert.equal(phone.run(`isPageUrl(${JSON.stringify(url)})`), false, url);
}
process.exit(0);
