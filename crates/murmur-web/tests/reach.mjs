// A phone outside the tailnet gets no byte of the page, so the page of another
// device says before whether a phone can come. The words are those of the
// terminal and the window.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(''); }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const context = vm.createContext({
  draw() {},
  Node, URL, console, AbortSignal: {}, setInterval() {}, setTimeout() {}, clearTimeout() {},
  document: {
    hidden: false, createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), addEventListener() {},
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(), querySelector: () => ({}),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'http://100.64.0.1:47801/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 390,
});
context.window = context;
const listed = [...fs.readFileSync('src/assets.rs', 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
vm.runInContext(listed.slice(0, -1).map((path) => fs.readFileSync(path, 'utf8')).join('\n'), context);
const run = (code) => vm.runInContext(code, context);
// The sheets that are loaded later, as the module they are.
run(`(() => { ${[...fs.readFileSync('src/sheets.rs', 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n')} })()`);
const lines = (status) => JSON.parse(run(`JSON.stringify(sheets.made.reachLines(${JSON.stringify(status)}))`));
const HOUR = 3600000;
run('state.skew = 0');
const ago = (millis) => Date.now() - millis;

const phone = (state, since = null, system = 'ios') => ({ name: 'pocket', system, state, since });
const here = (phones, page = null) => ({ web: 'http://100.64.0.1:47801/', machines: [], roles: {}, reach: { phones, page, at: Date.now() } });
const there = (phones, page) => ({
  web: null,
  roles: { page_url: 'http://100.64.0.2:47801/' },
  machines: [{ name: 'desk', is_this: true, facts: { roles: { page_url: 'http://100.64.0.1:47801/' } } },
    { name: 'tower', is_this: false, facts: { roles: { page_url: 'http://100.64.0.2:47801/' } } }],
  reach: { phones, page, at: Date.now() },
});

test('the page uses the sentences of the terminal and the window', () => {
  const rust = fs.readFileSync('../murmur-proto/src/reach.rs', 'utf8');
  const constants = [...rust.matchAll(/pub const (\w+): &str =\s*"((?:[^"\\]|\\\s*\n\s*|\\.)*)";/g)];
  assert.equal(constants.length, 8, 'every sentence with a name');
  const page = fs.readFileSync('page/sheets/reach.js', 'utf8');
  for (const [, name, text] of constants) {
    assert.ok(page.includes(`const ${name} = '${text.replace(/\\\s*\n\s*/g, '')}';`), name);
  }
  // Those with a name in them are compared as the Human reads them.
  const said = (text) => assert.ok(rust.replace(/\\\s*\n\s*/g, '').includes(text.replaceAll('pocket', '{name}').replaceAll('tower', '{there}')), text);
  const all = [
    ...lines(here([phone('opened'), phone('idle'), phone('connected'), phone('away')])),
    ...lines(there([], 'silent')), ...lines(there([], 'closed')), ...lines(there([], 'answers')),
  ];
  for (const { text, fix } of all) {
    said(text);
    if (fix) said(fix);
  }
  assert.equal(all.length, 4 + 3 * 2);
});

test('a phone that is away is told how to come back, and how to stay', () => {
  const [line] = lines(here([phone('away', ago(9 * HOUR))]));
  assert.equal(line.tone, 'warn');
  assert.equal(line.text, 'pocket is not connected to your tailnet, so the page cannot open on it. It was connected 9 h ago.');
  assert.equal(line.fix, 'Open the Tailscale app on it and switch it on. Then load the page again.');
  assert.match(line.keep, /^So that it stays connected: in the Tailscale app, tap your picture and turn on VPN On Demand\.$/);
  assert.match(lines(here([phone('away', 5, 'android')]))[0].keep, /Always-on VPN for Tailscale/);
  // One that never connected does not know the app yet.
  assert.equal(lines(here([phone('away')]))[0].keep, null);
});

test('no phone, an unknown tailnet and an older machine differ', () => {
  assert.deepEqual(lines(here([])).map(({ tone, text }) => [tone, text]), [['warn', 'No phone of yours is in the tailnet.']]);
  assert.match(lines(here([]))[0].fix, /^Install the Tailscale app on the phone and sign in with the same user/);
  const [unknown, ...rest] = lines(here(null));
  assert.equal(unknown.tone, 'plain');
  assert.match(unknown.text, /^murmur cannot tell if your phone is connected\./);
  assert.equal(rest.length, 0);
  assert.deepEqual(lines({ web: 'http://100.64.0.1:47801/', machines: [], roles: {} }), []);
});

test('a machine without the page names the one that has it', () => {
  const [page, pocket] = lines(there([phone('connected')], 'silent'));
  assert.equal(page.tone, 'bad');
  assert.equal(page.text, 'This machine gets no answer from the page on tower.');
  assert.match(page.fix, /tower is on, and that its firewall lets in TCP port 47801/);
  assert.equal(pocket.tone, 'good');
});

test('the name of a phone is shown as text', () => {
  const drawn = run(`h('div', null, sheets.made.reachView(${JSON.stringify(here([{ name: '<b>x</b>', system: 'ios', state: 'connected', since: null }]))}))`);
  assert.match(drawn.text, /<b>x<\/b> is connected to your tailnet/);
});

test('the pairing sheet says it above the code, until a device opened the page', () => {
  run(`state.status = ${JSON.stringify({ ...here([phone('away', ago(HOUR))]), visits: [], phones: [] })}`);
  const sheet = (seen) => run(`h('div', null, sheets.made.pairBody({ kind: 'pair', known: [], seen: ${JSON.stringify(seen)}, waiting: false, failure: null, url: 'http://100.64.0.1:47801/#pair=x', expires: Date.now() + 60000, code: null }))`).text;
  assert.match(sheet([]), /^Scan this[^]*pocket is not connected to your tailnet.*Open the Tailscale app on it and switch it on[^]*Valid for/, 'above the code, where a phone shows it without scrolling');
  run(`state.status.visits = [{ address: '100.64.0.9', at: Date.now() }]`);
  assert.match(sheet([]), /A device opened the page\. Confirm on it to pair it\./);
  assert.doesNotMatch(sheet([]), /not connected/);
});
