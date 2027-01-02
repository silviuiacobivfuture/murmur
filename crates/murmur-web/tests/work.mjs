// Runs the scripts of the page against invented work of an agent, with a
// stand-in for the browser and the server.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const made = new Set();
class Node {
  constructor(data, tag) {
    Object.assign(this, { data, tag, kids: [], attributes: {}, style: { setProperty() {} } });
    if (tag) made.add(tag);
  }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) {
    assert.ok(!name.startsWith('on'), `browsers block ${name} as an attribute`);
    this.attributes[name] = value;
  }
  addEventListener() {}
  cloneNode() { return this; }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(' '); }
  all(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.all(matches))]; }
}

const context = vm.createContext({
  Node, URL, console, setInterval() {}, setTimeout, clearTimeout, AbortController,
  requestAnimationFrame() {},
  document: {
    createElement: (tag) => new Node(undefined, tag), createElementNS: (_, tag) => new Node(undefined, tag),
    createTextNode: (data) => new Node(data), getElementById: (id) => (id === 'messages' ? null : new Node()), addEventListener() {}, querySelectorAll: () => [],
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener() {}, navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', href: 'https://desk.example/' },
  innerWidth: 1280,
});
context.window = context;
const filesOf = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
// The last one starts the page, and what draws the work comes later.
const listed = [...filesOf('src/assets.rs').slice(0, -1), ...filesOf('src/work.rs')];
vm.runInContext(`${listed.map((path) => fs.readFileSync(path, 'utf8')).join('\n')}
  function draw() {}
  const trail = [];`, context);
const run = (code) => vm.runInContext(code, context);
const soon = (millis = 20) => new Promise((ok) => { setTimeout(ok, millis); });
const shown = () => run("h('main', null, workView())");

// The server answers from a list, and what it was asked is kept.
const asked = [];
let answers = [];
context.serve = async (path, body, patience, room, stop) => {
  asked.push({ path, body: body && JSON.parse(JSON.stringify(body)), stop });
  const answer = answers.shift();
  if (answer === undefined) return new Promise(() => {});
  if (answer.code) throw answer;
  return answer;
};
run('call = serve');

let line = 0;
const entry = (actor, kind, text, more = {}) => {
  line += 1;
  return {
    cursor: `c${line}`, block: 0, at: 1000 * line, actor, kind, name: '', text, size: text.length, is_cut: false, failed: false,
    sensitive: false, call: null, subagent: null, ...more,
  };
};
const used = (call, name, input, result = 'fine', more = {}) => [
  entry('agent', 'tool', input, { name, call }), entry('agent', 'result', result, { call, ...more }),
];
const page = (entries, more = {}) => ({ entries, older: null, newer: 'end', state: 'ok', skipped: 0, ...more });
const agent = (name) => ({ name, title: '', status: 'working', folder: '', policy: { policy: 'ask', source: 'default' } });
const machine = (n, name, more = {}) => ({ id: [n], name, online: true, is_this: n === 1, facts: null, agents: [agent('api')], ...more });
const begin = (who, given, more = {}) => {
  context.given = {
    machines: [machine(1, 'desk'), machine(2, 'laptop'), machine(3, 'annpc', { is_foreign: true, human: 'Ann' })], questions: [], approvals: [],
    rooms: [{ id: 'one', is_shown: true, is_own: true }], pin_set: false, ...more,
  };
  answers = given;
  asked.length = 0;
  context.who = who;
  run("Object.assign(state, { phase: 'ready', connection: 'online', unlocked: false, status: given, view: 'Agents' }); forgetWork(); work.agent = null; openWork(who); tendWork()");
};
const titles = () => shown().all((node) => node.attributes.class === 'fold-line').map((node) => node.text.replace(/\s+/g, ' ').trim());
const press = (text) => {
  const [button] = shown().all((node) => node.tag === 'button' && node.text.includes(text));
  assert.ok(button, `${text} in ${shown().text}`);
  button.onclick();
};

// Steps that follow each other are one line in plain words, and closed.
const four = ['a', 'b', 'c', 'd'].flatMap((name) => used(`r${name}`, 'Read', `file_path: src/${name}.rs`));
const steps = [...four, ...used('again', 'Read', 'file_path: src/a.rs'), ...used('b1', 'Bash', 'command: cargo test', 'SECRET OUTPUT'),
  ...used('b2', 'Bash', 'command: cargo clippy', 'bad', { failed: true })];
const hostile = '<img src=x onerror=alert(1)> [run](javascript:alert(1))\u202e';
begin('api@desk', [page([entry('human', 'text', hostile), entry('agent', 'thinking', 'My thoughts'), entry('agent', 'text', 'I look.'), ...steps])]);
await soon();
assert.match(titles().at(-1), /^Read 4 files, ran 2 commands 1 failed/);
assert.ok(!shown().text.includes('SECRET OUTPUT') && !shown().text.includes('My thoughts'));
press('Read 4 files');
assert.ok(titles().some((title) => title.startsWith('Ran cargo clippy Failed')), titles().join('\n'));
assert.ok(!shown().text.includes('SECRET OUTPUT'));
press('Ran cargo test');
assert.ok(shown().text.includes('SECRET OUTPUT'));

// Text stays text.
assert.ok(shown().text.includes('<img src=x onerror=alert(1)> [run](javascript:alert(1))'));
assert.ok(!shown().text.includes('\u202e'));
for (const tag of ['a', 'img', 'script', 'iframe']) assert.ok(!made.has(tag), tag);

// It waits for news from where it ended, and stops at once when it is left.
await soon(350);
assert.deepEqual([asked[1].body.at, asked[1].body.wait_ms], [{ after: 'end' }, 20000]);
const polled = asked[1].stop.signal;
run("state.view = 'Agents'; tendWork()");
assert.ok(polled.aborted);

// A group stays open when it grows at either end, and a result finds its use.
const [use, result] = used('split', 'Read', 'file_path: src/z.rs');
begin('api@desk', [page([result, ...used('n1', 'Bash', 'command: ls')], { older: 'c9' })]);
await soon();
press('Ran 1 command');
answers = [page([], { older: 'c5', skipped: 3 }), page([...used('o1', 'Grep', 'pattern: x'), use])];
await run('loadWork(trackOf(null))');
// The first of these pages was empty, but not the last one.
assert.deepEqual(asked.filter(({ body }) => body.at.before).map(({ body }) => body.at.before), ['c9', 'c5']);
context.more = page(used('n2', 'Bash', 'command: pwd'));
run("absorbWork(trackOf(null), more, 'after')");
assert.match(titles()[0], /^Searched 1 time, read 1 file, ran 2 commands/);
assert.equal(titles().length, 5);
assert.ok(shown().text.includes('3 records of a kind that murmur does not know are not shown'));

// A replaced transcript is read again from the start.
run("absorbWork(trackOf(null), { state: 'changed', entries: [] }, 'after')");
assert.equal(run('trackOf(null).loaded'), false);

// What looks like a secret is hidden, also in the title of its step.
begin('api@desk', [page([entry('human', 'text', 'my token abc', { sensitive: true }), entry('agent', 'tool', 'command: export T=abc', { name: 'Bash', call: 's', sensitive: true })])]);
await soon();
press('Ran a command');
assert.ok(!shown().text.includes('abc'), shown().text);
press('Show');
assert.ok(shown().text.includes('my token abc'));
assert.ok(!shown().text.includes('export T'));

// A subagent that names itself does not go round in circles.
const task = (id) => [entry('agent', 'tool', 'description: Look\nsubagent_type: Explore', { name: 'Agent', call: 'self', subagent: id })];
begin('api@desk', [page(task('x1'))]);
await soon();
answers = [page(task('x1'))];
press('Subagent Explore');
shown();
await soon();
assert.equal(asked.at(-1).body.subagent, 'x1');
assert.equal(titles().length, 2);

// Without its ID, reading again from its use finds it.
begin('api@desk', [page([...task(null), entry('agent', 'result', 'Found it', { call: 'self' })])]);
await soon();
press('Subagent Explore');
assert.ok(shown().text.includes('Its steps were not found'));
const { cursor } = run('trackOf(null).entries.values().next().value');
answers = [page([{ ...run('trackOf(null).entries.values().next().value'), subagent: 'y2' }]), page([entry('agent', 'text', 'Do look')])];
press('Look again');
await soon();
assert.deepEqual(asked.at(-1).body.at, { after: cursor });
shown();
await soon();
assert.ok(shown().text.includes('Do look'));

// Long texts come in parts, and a picture is only named.
begin('api@desk', [page([entry('agent', 'text', 'start', { is_cut: true, size: 90000 }), ...used('p', 'Shot', '', '', { name: 'image/png', size: 5000 })])]);
await soon();
answers = [{ text: 'start and ', next: 10, state: 'ok' }, { text: 'end', next: null, state: 'ok' }];
press('Show more');
await soon();
press('Show more');
await soon();
assert.ok(shown().text.includes('start and end') && !shown().text.includes('Show more'));
assert.deepEqual(asked.filter(({ path }) => path === 'block').map(({ body }) => body.offset), [0, 10]);
press('Used Shot');
assert.ok(shown().text.includes('image/png, 5.0 kB'));

// What stands in the way is said with what helps, and not asked again and again.
const failure = (code) => ({ code, message: 'no', why: 'why', fix: 'fix' });
for (const [code, says] of [['work.pin_needed', 'Set a PIN'], ['work.outdated', 'murmur on laptop is too old'],
  ['work.missing', 'after the current turn'], ['work.away', 'laptop cannot be reached']]) {
  begin('api@laptop', [failure(code)]);
  await soon();
  run('tendWork()');
  assert.ok(shown().text.includes(says), `${code}: ${shown().text}`);
  assert.equal(asked.length, 1, code);
}
answers = [page([entry('agent', 'text', 'Back')])];
run('given.machines[1].agents[0].status = "idle"; tendWork()');
await soon();
assert.ok(shown().text.includes('Back'));

// Nothing is kept once the page is locked, shows another room or is signed out.
const forgets = async (change) => {
  begin('api@desk', [page([entry('human', 'text', 'private')])]);
  await soon();
  assert.equal(run('work.tracks.size'), 1);
  run(`${change}; tendWork()`);
  assert.equal(run('work.tracks.size + work.opened.size + work.talks.items.size'), 0, change);
  assert.equal(run('work.poll'), null);
};
await forgets('state.status.pin_set = true');
assert.ok(shown().text.includes('it needs your PIN'));
await forgets('here.turn += 1');
assert.equal(run('state.view'), 'Agents');
run('work.turn = here.turn');
await forgets("state.phase = 'outside'");

// The connection of another room with a PIN is for everything, so waiting
// there would hold up the rest.
begin('api@desk', [page([])], { pin_set: true, rooms: [{ id: 'one' }, { id: 'two', is_shown: true, is_own: true }] });
run('state.unlocked = true; tendWork()');
await soon(3100);
assert.equal(asked.at(-1).body.wait_ms, 0);

// Nobody has touched the page for long: it stops reading and locks.
run('human.at = Date.now() - UNATTENDED - 1');
const before = asked.length;
run('lockUnattended(); tendWork()');
await soon();
assert.equal(run('state.unlocked'), false);
assert.ok(!asked.slice(before).some(({ path }) => path === 'work'), JSON.stringify(asked.slice(before)));
assert.ok(asked.slice(before).some(({ path }) => path === 'lock'));
run('human.at = Date.now()');

// Agents of others are never asked for their work, only what they exchanged.
begin('api@annpc', []);
run('tendWork()');
assert.ok(asked.every(({ path }) => path.startsWith('history?')), JSON.stringify(asked));
run("work.tab = 'work'");
assert.ok(shown().text.includes('Only Ann can read this'));

// With others: messages, and prompts of the terminal that were not messages.
const message = (n, from, to, text) => ({
  id: { author: [n === 3 ? 2 : 1], sequence: n }, machine: n === 3 ? 'laptop' : 'desk', timestamp: { millis: 1000 * n, counter: 0 },
  event: { message: { from, to, machine: to.machine === 'desk' ? [1] : [2], team: null, text, attachments: [], reply_to: null } }, state: 'delivered',
});
const own = { agent: 'api', machine: 'desk' };
line = 0;
const work = [entry('human', 'text', 'Through murmur'), entry('human', 'text', 'Typed here'), entry('agent', 'text', 'My answer')];
begin('api@desk', [page(work)]);
await soon();
answers = [[message(4, { agent: 'api' }, { agent: 'api', machine: 'laptop' }, 'A question'), message(3, { agent: 'api' }, own, 'From laptop'), message(1, 'user', own, 'Through murmur')]];
run("work.tab = 'with'; tendWork()");
await soon();
assert.equal(asked.at(-1).path, 'history?limit=60&with=api@desk');
const talks = shown().all((node) => node.tag === 'article');
const said = talks.map((node) => node.all((kid) => kid.attributes.class === 'text')[0].text);
assert.deepEqual(said, ['Through murmur', 'Typed here', 'From laptop', 'A question']);
const bars = talks.map((node) => node.all((kid) => (kid.attributes.class || '').startsWith('bar '))[0].attributes.class);
assert.deepEqual(bars, ['bar human', 'bar human', 'bar peer', 'bar agent']);
run("work.talks.filter = 'agents'");
assert.equal(shown().all((node) => node.tag === 'article').length, 2);

// What draws the work comes as a script of its own. Until then the head and the field to
// write are in their places, and a script that does not come can be asked for again.
run("work.talks.filter = 'all'; work.tab = 'work'; here.drawn = workScript.made; Object.assign(workScript, { made: null, loading: Promise.resolve() })");
for (const tab of ['work', 'with']) {
  run(`work.tab = '${tab}'; tendWork()`);
  assert.match(shown().text, /With others[^]*Opening/);
  assert.ok(shown().all((node) => node.tag === 'textarea').length, 'the field to write stays');
}
run('Object.assign(workScript, { loading: null, failure: OFFLINE })');
assert.match(shown().text, /This page was not loaded[^]*Try again/);
run('Object.assign(workScript, { failure: null, made: here.drawn })');
assert.ok(!/Opening|Try again/.test(shown().text));
process.exit(0);
