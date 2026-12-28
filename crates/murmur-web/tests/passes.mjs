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
    navigator: { platform: 'Linux', userAgent: '' },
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
  page.run('recallPlaces(); takeCode(); takePass()');
  if (!page.run('welcome.code')) page.started = page.run('reconnect()');
  return page;
}

const machine = (name, isThis, url) => ({
  id: [name.length], name, online: true, is_this: isThis, agents: [], facts: { roles: { able: true, page_url: url } },
});
const statusOf = (name) => ({
  now: Date.now(), phone: 'pixel', unlocked: false, problems: [],
  status: {
    session: 'home', machines: [machine('desk', name === 'desk', DESK), machine('laptop', name === 'laptop', LAPTOP)],
    teams: [], approvals: [], questions: [], transfers: [], phones: ['pixel'], sessions: [], humans: [], visits: [], roles: {}, web: DESK,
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
assert.ok(!phone.notice().includes('has taken over'));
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
assert.match(phone.notice(), /desk does not answer\. laptop has taken over/);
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
assert.equal(second.run('notices.done.text'), 'desk does not answer. laptop has taken over');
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
const moved = { code: 'main.elsewhere', message: 'laptop serves the page', why: 'x', fix: 'y', machine: 'laptop', url: LAPTOP };
net.set(new URL(DESK).origin, (url) => (url.pathname === '/api/passes' ? [200, [other]] : [409, moved]));
net.set(new URL(LAPTOP).origin, serves('laptop', [], { '/api/here': () => [200, { seal: '5'.repeat(64), good: true }] }));
phone = open(DESK);
await wait(20);
assert.match(phone.notice(), /The page is on laptop now/);
await wait(60);
assert.equal(phone.went, `${LAPTOP}#pass=${other.code}&moved=desk`);

// Whoever is writing is not taken away.
phone = open(DESK);
phone.run("talk.drafts.set('api@desk', { ...draftFor('api@desk'), text: 'Hello' })");
await wait(80);
assert.equal(phone.went, null);
assert.ok(phone.notice().includes('is not sent yet'));

// It answers, but has too much to do. That is not a reason to go.
net.set(new URL(DESK).origin, () => [503, { code: 'web.busy', message: 'too many connections', why: 'x', fix: 'x' }]);
phone = open(DESK);
await wait(80);
assert.deepEqual([phone.run('awayNotice()'), phone.went], [null, null]);

// A removed phone forgets every way in.
net.set(new URL(DESK).origin, () => [401, { code: 'web.not_paired', message: 'x', why: 'x', fix: 'x' }]);
phone = open(DESK);
await wait(80);
assert.equal(phone.run('state.phase'), 'unpaired');
assert.deepEqual([phone.places(), phone.went], [[], null]);

// A refused pass is explained to a device that cannot get in otherwise.
net.set(new URL(LAPTOP).origin, (url) => (url.pathname === '/api/enter'
  ? [403, { code: 'web.bad_pass', message: 'this device could not get in with its pass', why: 'x', fix: 'x' }] : [401, { code: 'web.not_paired', message: 'x', why: 'x', fix: 'x' }]));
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
for (const url of ['javascript:alert(1)', 'https://100.64.0.2/', 'http://a/x', 'http://a b/', 'http://a@b/']) {
  assert.equal(phone.run(`isPageUrl(${JSON.stringify(url)})`), false, url);
}
process.exit(0);
