// The screen of the log on the page: it asks for the password, shows the records of all
// machines in one list, says "Not known" where nothing is known, and forgets all of it.

import assert from 'node:assert/strict';
import fs from 'node:fs';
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
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].filter(Boolean).join(' '); }
  get all() { return [this, ...this.kids.flatMap((kid) => kid.all)]; }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const status = {
  version: '0.9.0', room: 'home', pin_set: false, lead: null, transfers: [], phones: [], questions: [], approvals: [], changes: [], removed_talks: [], humans: [], invitations: [], popups: 'simple', login: { has_password: true, machines: [] },
  machines: ['desk', 'laptop'].map((name, index) => ({ id: [index + 1], name, online: !index, is_this: !index, facts: null, round_trip_micros: null, queued: 0, agents: [] })),
  rooms: [{ id: 'a'.repeat(32), name: 'home', is_own: true, is_shown: true, has_page: true, machines: 2, online: 1, waiting: 0, agents: [], pin_set: false }],
  settings: { purpose: { text: '' }, done: { text: '' }, rules: { text: '' }, language: 'en', approval: 'ask', tasks: false, projects: [], finisher: 'you', agents: [], lacks: [] },
};
const RIGHT = 'correct horse battery';
const NOW = Date.now();
const record = (number, ago, more = {}) => ({ number, at: NOW - ago, level: 'info', part: 'files', text: `event ${number}`, times: 1, ...more });
const logsOf = {
  desk: { records: Array.from({ length: 150 }, (_, index) => record(index + 1, (150 - index) * 1000)), ahead: 0 },
  // Its clock is ten minutes ahead. What it did is one event that is older than most of desk.
  laptop: { records: [record(1, 140500 - 600000, { level: 'error', text: 'plan.pdf stopped', why: 'The connection ended.', fix: 'Connect `laptop` to power.', code: 'net.closed', about: 'file:1' })], ahead: 600000 },
};
const gone = { machine: 'laptop', gone: 'battery_empty', since: NOW - 60000, what: 'laptop does not answer', means: 'Probably its battery is empty.', next: 'Connect laptop to power.', facts: ['Its last signs: battery 4 %.'] };
const cell = (to, how) => ({ to, how: { machine: [9], reached: true, loss: 0, since: 0, code: '', ...how } });
const look = {
  reply: 'log_look', from: NOW - 3600000, until: NOW, notes: [{ level: 'warning', title: 'laptop does not answer', text: 'Probably its battery is empty.', since: NOW - 60000 }],
  machines: [
    { machine: 'desk', level: 'info', says: 'It is here. The computer is on for 4 days.', at: NOW, signs: { at: NOW, cpu: 340, memory: 410, swap: 0, disk: 930, heat: 610, uptime: 9, own_memory: 1 }, points: [{ at: NOW - 60000, cpu: 340, memory: 410, disk: 930, heat: 610 }], gaps: [{ from: NOW - 3600000, until: NOW - 60000, away: false }], to: [cell('laptop', { reached: false, since: NOW - 60000 })] },
    { machine: 'laptop', level: 'warning', says: 'laptop does not answer. Probably its battery is empty.', away: NOW - 60000, why: gone, at: NOW - 70000, signs: { at: NOW, cpu: 120, memory: 660, swap: 0, disk: 720, battery: 4, uptime: 9, own_memory: 1 }, gaps: [{ from: NOW - 60000, until: NOW, away: true }], to: [cell('desk', { micros: 24000, direct: true })], is_old: true },
  ],
};
const asked = [];
let isOver = false;
const answer = {
  open: ({ password }) => (password === RIGHT ? [204, null] : [409, { code: 'pair.rejected', message: 'that is not the password', why: 'w', fix: 'f' }]),
  close: () => [204, null],
  look: () => [200, look],
  read: ({ machines, wanted }) => {
    if (isOver) return [409, { code: 'login.password', message: 'this needs your murmur password', why: 'w', fix: 'f' }];
    const all = Object.entries(logsOf).filter(([name]) => !machines.length || machines.includes(name));
    return [200, { reply: 'log', machines: all.map(([machine, { records, ahead }]) => ({
      machine, ahead, records: records.filter(({ at, text }) => at - ahead >= (wanted.since || 0) && (!wanted.until || at - ahead <= wanted.until) && text.includes(wanted.text || '')).slice(-wanted.limit),
    })) }];
  },
};
const fetch = async (path, { body }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '').split('?')[0];
  const sent = body && JSON.parse(body);
  let [code, reply] = [200, null];
  if (name === 'history') reply = [];
  if (name === 'status') reply = context.given;
  if (name === 'asks/log') {
    asked.push(sent);
    [code, reply] = answer[sent.ask](sent);
  }
  return { status: code, ok: code < 300, headers: { get: () => null }, text: async () => (reply ? JSON.stringify(reply) : '') };
};
const ticks = [];
const context = vm.createContext({
  Node, URL, console, fetch, AbortSignal: {}, crypto: globalThis.crypto, setInterval: (act, every) => { if (every === 1000) ticks.push(act); }, setTimeout, clearTimeout, queueMicrotask,
  document: {
    hidden: false, createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: () => new Node(), addEventListener() {}, querySelectorAll: () => [],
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
let scrolled = 0;
context.document.getElementById = (name) => (name === 'scroll-log' ? { scrollTop: scrolled } : ['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
run(`(() => { ${listed('src/log.rs')}\nwindow.logs = logs; window.forAgent = forAgent; window.shownRecords = shownRecords; })()`);
const settled = () => new Promise((ok) => { setTimeout(ok, 30); });
const view = () => run("h('div', null, logScript.made.logView())");
const has = (tree, ...texts) => { for (const text of texts) assert.ok(tree.text.includes(text), `${text} in ${tree.text}`); };
const lacks = (tree, ...texts) => { for (const text of texts) assert.ok(!tree.text.includes(text), `no ${text} in ${tree.text}`); };
const press = async (test) => {
  const found = view().all.find((node) => node.attributes.type === 'button' && test(node)) || assert.fail(`no button in ${view().text}`);
  assert.notEqual(found.attributes['aria-disabled'], 'true', found.text);
  found.onclick();
  await settled();
};
const named = (name) => (node) => (node.attributes['aria-label'] || node.text).trim() === name;
const row = (words) => (node) => 'data-item' in node.attributes && node.text.includes(words);
const reads = () => asked.filter(({ ask }) => ask === 'read');

context.given = { now: NOW, phone: 'phone', unlocked: true, here: false, problems: [], status };
run('applyStatus(given); state.phase = "ready"; state.connection = "online"; state.view = "Log"');

// Nothing is asked for before the password, and a wrong one says so and is forgotten.
has(view(), 'Events', 'Machines', 'Connections', 'Texts of messages are never in it', 'asks for your murmur password');
assert.equal(asked.length, 0);
run('logs.password = "a guess"');
await press(named('Open the log'));
has(view(), 'that is not the password');
assert.equal(run('logs.password'), '');
assert.equal(reads().length, 0);
context.right = RIGHT;
run('logs.password = right');
await press(named('Open the log'));
assert.ok(reads()[0].screen.length >= 32);
assert.equal(reads()[0].screen, asked.findLast(({ ask }) => ask === 'open').screen);
assert.ok(!JSON.stringify(reads()).includes(RIGHT));

// 100 of desk came, so what laptop did before them waits until the older ones are here.
assert.equal(run('shownRecords(logs.list).length'), 100);
has(view(), 'event 150', 'Show older events');
lacks(view(), 'plan.pdf');
await press(named('Show older events'));
assert.equal(reads().at(-1).wanted.until, NOW - 100000);
assert.equal(run('shownRecords(logs.list).length'), 151, 'each of them once');
const order = [...run('shownRecords(logs.list).map(({ machine, record }) => `${machine} ${record.number}`)')];
assert.deepEqual(order.slice(139, 142), ['desk 11', 'desk 10', 'laptop 1'].sort((a, b) => order.indexOf(a) - order.indexOf(b)));
assert.equal(order.indexOf('laptop 1'), order.indexOf('desk 10') + 1, 'by the clock of this computer');
has(view(), 'There is nothing older with these filters');

// One opens in place, with why and what to do. Without them nothing is invented.
await press(row('plan.pdf'));
has(view(), 'The connection ended.', 'Connect', 'to power.', 'net.closed', 'What happened around it', 'Copy for an agent');
const copied = run('forAgent(shownRecords(logs.list).find(({ machine }) => machine === "laptop"))');
for (const words of ['Machine: laptop', 'Why: The connection ended.', 'murmur explain net.closed', 'Same case: file:1', 'Severity: Error']) assert.ok(copied.includes(words), copied);
await press(row('event 150'));
has(view(), 'Why: Not known', 'Nothing. This is only information.');

// What is around an event comes from all machines, with all details, and the list stays.
await press(row('plan.pdf'));
await press(named('What happened around it'));
const around = reads().at(-1);
assert.equal(around.wanted.level, 'detail');
assert.equal(around.wanted.until - around.wanted.since, 60000);
assert.deepEqual(around.machines, []);
has(view(), 'What all machines did from', 'Back to all events');
await press(named('Back to all events'));
assert.equal(run('shownRecords(logs.list).length'), 151);

// New ones wait while somebody reads, and come at once at the top.
const follow = async () => { run('logs.asked = Date.now() - 6000'); ticks.forEach((act) => act()); await settled(); };
logsOf.desk.records.push(record(151, -1000));
await follow();
assert.equal(reads().at(-1).follow, true);
lacks(view(), 'event 151');
has(view(), 'Show 1 new event');
await press(named('Show 1 new event'));
has(view(), 'event 151');
logsOf.desk.records.push(record(152, -2000));
await follow();
has(view(), 'event 152');
scrolled = 400;
logsOf.desk.records.push(record(153, -3000));
await follow();
lacks(view(), 'event 153');
scrolled = 0;

// Filters ask again, and a list without any record says why it is empty.
run('logs.filter.text = "nothing has this"; logs.filter.time = "all"');
run('logScript.made.aim("events", "desk")');
await settled();
assert.deepEqual(reads().at(-1).machines, ['desk']);
assert.equal(reads().at(-1).wanted.since, undefined);
has(view(), 'No record fits', 'Show everything');
await press(named('Show everything'));
assert.equal(reads().at(-1).wanted.text, undefined);

// A machine that does not answer is named, and agents may be kept out.
logsOf.laptop.why = { code: 'net.unreachable', message: 'm', why: 'it is off', fix: 'f' };
const plainRead = answer.read;
answer.read = (sent) => { const [code, reply] = plainRead(sent); for (const one of reply.machines || []) if (one.machine === 'laptop') one.why = logsOf.laptop.why; return [code, reply]; };
await press(named('Show everything')).catch(() => {});
run('logScript.made.aim("events", "laptop")');
await settled();
has(view(), 'laptop does not answer', 'It is off. Only its warnings and errors are here');
run('state.status.log_closed = true');
await press(row('plan.pdf'));
has(view(), 'Agents may not read the log');

// The machines and the ways between them need no password.
run('logScript.made.aim("machines")');
ticks.forEach((act) => act());
await settled();
has(view(), 'The computer is on for 4 days', 'Away since', 'Probably its battery is empty', 'What to do:', 'Its last signs: battery 4 %', '93 %', '61 °C', 'The values are its last signs', 'Not known:', 'Away:');
run('logScript.made.aim("reach")');
has(view(), 'laptop does not answer, since', 'No answer', 'Not known', 'Last: 24 ms');
context.innerWidth = 390;
has(view(), 'desk → laptop', 'laptop → desk');
context.innerWidth = 1280;

// An old page of it is closed by the daemon, and then nothing of it stays.
run('logScript.made.aim("events")');
isOver = true;
await follow();
assert.equal(run('logs.list.known.size'), 0);
has(view(), 'The log was closed', 'Open the log');
isOver = false;
run('logs.password = right');
await press(named('Open the log'));
run('logScript.made.leave()');
await settled();
assert.equal(asked.at(-1).ask, 'close');
assert.equal(run('logs.list.known.size'), 0);
assert.equal(run('logs.screen'), null);
has(view(), 'asks for your murmur password');
