// The commands of an agent after a slash, what came of them, its model and its effort. The
// daemon is imitated.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { counted, quiet } from './quiet.mjs';

class Node {
  constructor(name, data) { Object.assign(this, { nodeName: name, data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  hasAttribute(name) { return name in this.attributes; }
  addEventListener() {}
  cloneNode() { return this; }
  remove() {}
  focus() {}
  contains() { return false; }
  scrollIntoView() {}
  getBoundingClientRect() { return { top: 0 }; }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(''); }
  get all() { return [this, ...this.kids.flatMap((kid) => kid.all)]; }
}
const asked = [];
const answers = { status: () => [200, { now: Date.now(), phone: 'phone', unlocked: run('state.unlocked'), here: false, problems: [], status: run('state.status') }] };
const later = () => new Promise((ok) => { setTimeout(ok, 2); });
const settled = () => quiet(8);
const fetch = async (path, { body }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '');
  const read = body && JSON.parse(body);
  if (!['status', 'inbox', 'history'].includes(name)) asked.push([name, read]);
  await later();
  const [status, reply] = (answers[name] || (() => [204]))(read);
  return { status, ok: status < 300, headers: { get: () => null }, text: async () => (reply ? JSON.stringify(reply) : '') };
};
const storage = () => ({ kept: [], getItem: () => null, setItem(name, value) { this.kept.push(value); }, removeItem() {} });
const context = vm.createContext({
  Node, URL, TextEncoder, crypto, console, fetch: counted(fetch), AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout,
  document: {
    hidden: false, activeElement: new Node('BODY'), addEventListener() {}, querySelector: () => null,
    createElement: (name) => new Node(name), createElementNS: (_, name) => new Node(name), createTextNode: (data) => new Node('#text', data),
    getElementById: () => new Node('DIV'), documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node('BODY'),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const text = (paths) => paths.map((path) => fs.readFileSync(path, 'utf8')).join('\n');
vm.runInContext(text(listed('src/assets.rs').slice(0, -1)), context);
const run = (code) => vm.runInContext(code, context);
const drawn = (code) => run(`h('div', null, ${code})`);
context.draw = () => {};
context.trail = [];
const nameOf = (node) => node.attributes['aria-label'] || node.text;
const find = (tree, name) => tree.all.find((node) => node.nodeName === 'button' && nameOf(node) === name) || assert.fail(`no button "${name}" in ${tree.text}`);
const press = (tree, name) => {
  const { onclick } = find(tree, name);
  assert.ok(onclick, `"${name}" cannot be pressed: ${find(tree, name).attributes['data-tip']}`);
  return onclick();
};
const byId = (tree, id) => tree.all.find((node) => node.attributes.id === id) || assert.fail(`nothing is called ${id}`);
const write = (tree, id, value) => byId(tree, id).oninput({ target: { value } });
const buttons = (tree) => tree.all.filter(({ nodeName }) => nodeName === 'button').map(nameOf);
const sent = () => asked.splice(0);


const agent = (name) => ({ name, title: '', activity: '', folder: '/w', since: 5, status: 'idle', policy: { policy: 'ask', source: 'default' } });
const now = Date.now();
context.given = {
  room: 'home', version: '0.9.0', problems: [], transfers: [], phones: [], approvals: [], questions: [], lead: null, pin_set: true,
  machines: [
    { id: [1], name: 'desk', online: true, is_this: true, is_foreign: false, agents: [agent('api')],
      facts: { restartable: [], starts: { now: [], asked_for: [], agents: [] }, tunes: { api: { tune: { model: 'sonnet' }, mark: 1 } },
        subagents: { api: [{ id: 'a1', kind: 'Explore', task: 'Look', doing: '', since: now }] }, ended_subagents: {} } },
    { id: [2], name: 'laptop', online: true, is_this: false, is_foreign: true, human: 'bob', agents: [agent('web')], facts: { restartable: [], starts: { now: [], asked_for: [], agents: [] }, subagents: {} } },
  ],
  settings: { tasks: false, lacks: [], agents: [], projects: [] }, tasks: [], plane: null,
};
const command = (name, about, usable = 'runs', source = 'built_in') => ({ name, about, source, usable });
let now_ = {
  conversation: 'ab12', way: 'live', now: { model: 'sonnet', effort: 'high' }, chosen: { agent: {}, subagents: {}, each: {} }, subagents: {},
  commands: [command('compact', 'Free up context'), command('context', 'Show what fills it'), command('release', 'Prepare a release', 'runs', 'own'),
    command('login', 'Sign in', { blocked: { why: 'It asks in the terminal.', instead: 'Type it there.' } })],
  runs: [{ id: 'r0', command: 'context', at: now - 5000, state: { done: { text: '81k of 200k', at: now } } }],
};
let next = () => [200, { reply: 'drive', drive: 'began', id: 'r1' }];
answers['asks/drive'] = (body) => (body.ask === 'look' ? [200, { reply: 'drive', drive: 'state', ...now_ }] : next(body));
run('state.phase = "ready"; state.connection = "online"; state.status = given; state.unlocked = false');
vm.runInContext(`(() => { ${text(listed('src/chat.rs'))} })()`, context);
vm.runInContext(`(() => { ${text(listed('src/agents.rs'))} })()`, context);
vm.runInContext(`(() => { ${text(listed('src/drive.rs'))} })()`, context);
const field = () => run('composer("api@desk")');
const type = (value) => byId(field(), 'composer').oninput({ target: { value, selectionStart: value.length, selectionEnd: value.length, style: {} } });
const key = (name) => byId(field(), 'composer').onkeydown({ key: name, preventDefault() {}, stopPropagation() {}, target: byId(field(), 'composer') });
const written = () => run('draftFor("api@desk").text');

// Without the PIN nothing is asked, and nothing of it is shown.
type('/');
assert.match(field().text, /Your PIN shows the commands/);
await settled();
assert.deepEqual(sent(), []);
assert.match(drawn('driveScript.made.lockedRuns("api@desk")').text, /Your PIN shows the commands that ran here/);

// The list is what the agent has, and it is asked for once.
run('state.unlocked = true');
field();
await settled();
assert.deepEqual(sent(), [['asks/drive', { ask: 'look', agent: { agent: 'api', machine: 'desk' } }]]);
assert.match(field().text, /\/compact.*\/context.*\/release/);
assert.match(field().text, /\/login.*It asks in the terminal\. Type it there\./);

// The keys go through it, and a name is filtered while it is typed.
type('/con');
assert.ok(!field().text.includes('/release'));
type('/rel');
key('Tab');
assert.equal(written(), '/release ');
type('/release 1.2');
key('Enter');
await settled();
const [[, ran]] = sent();
assert.deepEqual(ran, { ask: 'run', agent: { agent: 'api', machine: 'desk' }, command: 'release', words: '1.2', conversation: 'ab12' });
assert.equal(written(), '');

// The chat shows what came of it, so only the layout herdr says that it runs.
assert.ok(!run('notices.done && notices.done.text || ""').includes('/release'));
run('layout.isOpen = true');
type('/release 1.3');
key('Enter');
await settled();
run('layout.isOpen = false');
assert.match(run('notices.done.text'), /\/release runs\. The chat shows what comes of it/);
sent();

// One that does not run stays in the field, and nothing is sent.
type('/log');
key('Enter');
await settled();
assert.ok(!sent().some(([, body]) => body && body.ask === 'run'));
assert.equal(written(), '/log');

// A refused command keeps its text.
next = () => [409, { code: 'drive.moved', message: 'it is in another conversation', why: 'w', fix: 'f' }];
type('/compact ');
key('Enter');
await settled();
assert.equal(written(), '/compact ');
sent();

// A path and a space before the slash are messages.
for (const message of ['/etc/hosts is wrong', ' /compact']) assert.equal(run(`isCommand(${JSON.stringify(message)})`), false, message);
// Nobody runs commands in an agent of somebody else.
assert.equal(run('driveScript.made.seatOf("web@laptop")'), null);

// What came of one stands in the chat.
const runs = run('driveScript.made.runsOf("api@desk")');
assert.match(runs[0].view().text, /\/context.*Done.*81k of 200k/);

// The model is set at once if that is possible.
next = () => [200, { reply: 'drive', drive: 'set' }];
run('driveScript.made.openTune(driveScript.made.seatOf("api@desk"))');
await settled();
sent();
let sheet = drawn('state.overlay.view(state.overlay)');
assert.match(sheet.text, /It uses sonnet · high now\./);
assert.match(sheet.text, /It counts from the next step on/);
run('state.overlay.tune = { model: "opus" }');
drawn('state.overlay.view(state.overlay)');
run('state.overlay.submit()');
await settled();
assert.deepEqual(sent()[0][1], { ask: 'set', agent: { agent: 'api', machine: 'desk' }, tune: { model: 'opus' } });

// It starts again only after a yes.
now_ = { ...now_, way: 'restart' };
next = ({ sure }) => [200, { reply: 'drive', ...(sure ? { drive: 'set' } : { drive: 'restarts', lines: ['It keeps its conversation.'] }) }];
run('driveScript.made.openTune(driveScript.made.seatOf("api@desk"))');
await settled();
sheet = drawn('state.overlay.view(state.overlay)');
assert.match(sheet.text, /murmur asks you first/);
run('state.overlay.tune = { model: "haiku" }');
drawn('state.overlay.view(state.overlay)');
run('state.overlay.submit()');
await settled();
assert.ok(!sent().some(([, body]) => body && body.sure));
assert.match(drawn('state.overlay.view(state.overlay)').text, /Start api@desk again\?|It keeps its conversation/);

// Its subagents stand below it, folded.
assert.equal(run('conversationLines().filter((one) => one.of).length'), 1);
run('talk.unfolded.add("api@desk")');
assert.equal(run('conversationLines().filter((one) => one.of && one.one)[0].one.id'), 'a1');
assert.ok(run('listedConversations().every((one) => typeof one === "string")'));

// The context and the plan stand in the head, without a PIN and without a question to the machine.
// An answer of the daemon took its place meanwhile.
run('state.status = given');
const facts = run('given.machines[0].facts');
const bars = () => drawn('driveScript.made.gauges("api@desk")');
assert.match(bars().text, /Context.*not known.*Plan.*not known yet/);
const five = (percent, resets = Date.now() + 3600000) => ({ kind: 'five_hour', percent, resets });
const plan = (windows, more = {}) => ({ kind: 'plan', mark: 'm', at: Date.now() - 60000, windows, ...more });
facts.used = { context: { api: { tokens: { input: 1000, cache_read: 169000 }, window: 200000 } }, plans: { api: plan([five(41), { kind: 'seven_day', percent: 100 }]) } };
assert.match(bars().text, /Context85%.*5 h41%.*7 d100%/);
assert.match(bars().all.find(({ nodeName }) => nodeName === 'button').attributes['aria-label'], /Context: 85 percent, nearly full.*5 hours: 41 percent, begins again.*7 days: 100 percent, full/);
// Another agent of the same account said it later, and one of another account does not count.
facts.used.plans.web = plan([five(55)], { at: Date.now() });
facts.used.plans.docs = plan([five(99)], { at: Date.now(), mark: 'other' });
assert.match(bars().text, /5 h55%/);
delete facts.used.plans.web;
// Each state without a number has a word.
facts.used.plans.api = plan([five(41, Date.now() - 60000)]);
assert.match(bars().text, /5 hnew/);
for (const [one, said] of [[plan([]), 'not known yet'], [plan([], { kind: 'key' }), 'no plan'], [plan([], { kind: 'nobody' }), 'no login']]) {
  facts.used.plans.api = one;
  assert.ok(bars().text.includes(said), said);
}
delete facts.used.plans.api;
const { tunes } = facts;
facts.tunes = {};
assert.match(bars().text, /not told/);
facts.tunes = tunes;
facts.used.plans.api = plan([five(41)], { at: Date.now() - 2.5 * 3600000 });
assert.match(bars().text, /2 h ago/);
assert.equal(run('driveScript.made.gauges("web@laptop")'), null);

// The panel has all of it, for a typed command and for the menu.
vm.runInContext(`(() => { ${text(listed('src/work_limits.rs'))} })()`, context);
now_ = { ...now_, way: 'live', commands: [...now_.commands, { ...command('clear', 'Start anew', { blocked: { why: 'w.', instead: 'i.' } }), screen: 'context' }],
  used: { context: { tokens: { input: 170000 }, window: 200000 }, talk: { models: {}, subagents: {}, turns: 0 }, today: { models: {}, subagents: {}, turns: 0 }, all: { models: { a: { input: 5 } }, subagents: { output: 7 }, turns: 1, cost: { micros: 1200000 } } },
  about: { folder: '/w', version: '2.1.358', account: 'plan', servers: [['db', 'failed']], knows_servers: true } };
const panel = () => drawn('state.overlay.view(state.overlay)');
type('/status');
key('Enter');
await settled();
assert.equal(written(), '');
assert.ok(!sent().some(([, body]) => body && body.ask === 'run'));
for (const said of ['Usage and status: api', 'nearly full', '85 percent', 'This is an old value', 'whole Claude account', 'about $1.20', 'Estimate of Claude Code', 'Subagents: ', 'A Claude account', '2.1.358', 'dbNot connected']) assert.ok(panel().text.includes(said), said);
assert.ok(panel().text.indexOf('Folder') < panel().text.indexOf('This conversation'));
run('driveScript.made.openUsage(driveScript.made.seatOf("api@desk"))');
await settled();
assert.ok(panel().text.indexOf('Folder') > panel().text.indexOf('This conversation'));
// Without the PIN there are only the bars.
run('state.unlocked = false');
assert.match(panel().text, /Your PIN shows the cost and the status/);
assert.ok(!panel().text.includes('$1.20'));
run('state.unlocked = true; state.overlay = null');
sent();

// A new conversation begins only after a yes, and a no keeps the text.
next = ({ ask, sure }) => (ask === 'fresh' && !sure ? [200, { reply: 'drive', drive: 'asks', lines: ['It keeps its name.'] }] : [200, { reply: 'drive', drive: 'began', id: 'f1' }]);
type('/clear look at the tasks');
key('Enter');
await settled();
const orders = () => sent().map(([, body]) => body).filter((body) => body && body.ask === 'fresh');
const order = { ask: 'fresh', agent: { agent: 'api', machine: 'desk' }, conversation: 'ab12', words: 'look at the tasks' };
assert.deepEqual(orders(), [order]);
assert.match(panel().text, /Begin a new conversation in api on desk\?.*It keeps its name\./);
assert.equal(written(), '/clear look at the tasks');
press(panel(), 'Begin it');
await settled();
assert.deepEqual(orders(), [{ ...order, sure: true }]);
assert.equal(written(), '');

// The menu of the agent has the same ones.
const entries = run('chat.made.talkEntries("api@desk").map(({ name }) => name)');
assert.deepEqual(['Compact', 'New conversation', 'Usage', 'Status', 'MCP servers', 'CLAUDE.md', 'Skills'].filter((name) => !entries.includes(name)), []);
assert.ok(!run('chat.made.talkEntries("web@laptop").map(({ name }) => name)').includes('New conversation'));
run('driveScript.made.compact(driveScript.made.seatOf("api@desk"))');
await settled();
assert.ok(sent().some(([, body]) => body && body.ask === 'run' && body.command === 'compact'));

// The MCP servers: a list, one question with the password, and a form that never has a key.
vm.runInContext(`(() => { ${text(listed('src/parts.rs'))} })()`, context);
const found = { reply: 'drive', drive: 'parts', conversation: 'ab12', folder: "/w/it's", way: 'live', version: '', mode: '', is_live: true, plugins: [], markets: {}, rules: [], hooks: [], memory: [], unread: ['/w/.mcp.json'],
  servers: [{ name: 'db', scope: 'all', state: 'connected', shown: { kind: 'stdio', command: 'npx', args: ['db', '--token', '•••'], env: ['DB_KEY'] }, tools: ['find'] }, { name: 'prices', scope: 'other', state: 'needs-auth' }, { name: 'later', scope: 'cloud', state: 'sleeps' }] };
next = ({ ask, sure, change }) => [200, ask === 'parts' ? found : ask === 'read_server' ? { reply: 'drive', drive: 'server', name: 'shop', scope: 'all', server: { kind: 'stdio', command: 'npx', args: ['shop'], env: { KEY: { typed: 'abc' } } } }
  : change.turn_server ? { reply: 'drive', drive: 'began', id: 'm1' } : sure ? { reply: 'drive', drive: 'changed', text: 'The server is saved.', restart: true } : { reply: 'drive', drive: 'asks', lines: ['This program runs on that machine: npx'], password: Boolean(change.put_server) }];
const changes = () => sent().map(([, body]) => body).filter((body) => body && body.ask === 'change');
type('/mcp');
key('Enter');
await settled();
assert.equal(written(), '');
for (const said of ['MCP servers: api', 'murmur cannot read /w/.mcp.json', 'db', 'Connected', 'npx db --token •••', '1 tool', 'DB_KEY', 'It needs a login', 'Not from you', 'Not known']) assert.ok(panel().text.includes(said), said);
assert.ok(!buttons(panel()).includes('Change: prices') && !buttons(panel()).includes('Remove: prices'));
press(panel(), 'Log in: prices');
assert.ok(panel().text.includes("cd '/w/it'\\''s' && claude mcp login prices"));
sent();
press(panel(), 'Turn off: db');
await settled();
assert.deepEqual(changes(), [{ ask: 'change', agent: { agent: 'api', machine: 'desk' }, change: { turn_server: { name: 'db', on: false } }, sure: true }]);
// What is there stays, unless somebody types a new value.
press(panel(), 'Change: db');
press(panel(), 'Go on');
await settled();
const kept = { put_server: { name: 'db', scope: 'all', server: { kind: 'stdio', command: 'npx', args: ['db', '--token', '•••'], env: { DB_KEY: 'kept' } }, replaces: true } };
assert.deepEqual(changes(), [{ ask: 'change', agent: { agent: 'api', machine: 'desk' }, change: kept }]);
assert.ok(find(panel(), 'Save it').attributes['aria-disabled']);
write(panel(), 'server-password', 'pw');
press(panel(), 'Save it');
await settled();
const [saved] = changes();
assert.deepEqual([saved.sure, saved.password, saved.change], [true, 'pw', kept]);
assert.match(panel().text, /The server is saved\..*next start of the agent/);
// A pasted line fills in the form, and a secret keeps its name.
press(panel(), 'Add a server');
write(panel(), 'server-paste', 'claude mcp add shop -- npx shop');
press(panel(), 'Fill in the form');
await settled();
assert.ok(!panel().text.includes('abc'));
write(panel(), 'env-value-0', '~!shop-key');
press(panel(), 'Go on');
await settled();
assert.deepEqual(changes()[0].change.put_server, { name: 'shop', scope: 'all', server: { kind: 'stdio', command: 'npx', args: ['shop'], env: { KEY: { named: 'shop-key' } } } });
press(panel(), 'Back');
press(panel(), 'Back');
press(panel(), 'Remove: db');
await settled();
press(panel(), 'Remove it');
await settled();
assert.deepEqual(changes().map(({ change, sure, password }) => [change.remove_server.scope, sure, password]), [['all', undefined, undefined], ['all', true, undefined]]);
run('state.overlay = null');

// CLAUDE.md: what is typed stays, and a file that somebody changed meanwhile is shown first.
let there = { reply: 'drive', drive: 'memory', text: 'Use tabs.\r\n', mark: 'm1', path: '/w/CLAUDE.md' };
found.memory = [{ file: 'project', path: '/w/CLAUDE.md', bytes: 10 }, { file: 'local', path: '/w/CLAUDE.local.md' }];
next = ({ ask, sure }) => [200, ask === 'parts' ? found : ask === 'memory' ? there : sure ? { reply: 'drive', drive: 'changed', text: 'It is saved.', restart: true } : { reply: 'drive', drive: 'asks', lines: ['l'], password: true }];
const openFile = async () => {
  type('/memory');
  key('Enter');
  await settled();
  press(panel(), 'Open: CLAUDE.md of this folder');
  await settled();
};
await openFile();
assert.ok(find(panel(), 'Go on').attributes['data-tip'].includes('Nothing changed yet'));
write(panel(), 'memory-text', 'Mine\n');
run('state.overlay = null');
there = { ...there, text: 'Theirs\n', mark: 'm2' };
await openFile();
for (const said of ['your text from before', 'This is in the file now', 'Theirs']) assert.ok(panel().text.includes(said), said);
assert.equal(byId(panel(), 'memory-text').attributes.value ?? byId(panel(), 'memory-text').value, 'Mine\n');
sent();
press(panel(), 'Go on');
await settled();
write(panel(), 'server-password', 'pw');
press(panel(), 'Save it');
await settled();
const wish = { put_memory: { file: 'project', text: 'Mine\n', over: 'm2' } };
assert.deepEqual(changes().map(({ change, sure, password }) => [change, sure, password]), [[wish, undefined, undefined], [wish, true, 'pw']]);
assert.match(panel().text, /It is saved\./);
run('state.overlay = null');

// Skills: one goes into the chat and does not run.
type('/skills');
key('Enter');
await settled();
assert.match(panel().text, /Skills and commands: api.*Your own/);
const [skill] = buttons(panel()).filter((name) => name.startsWith('Put /'));
press(panel(), skill);
assert.equal(`Put ${written().trim()} into the chat`, skill);
assert.ok(!sent().some(([, body]) => body && body.ask === 'run'));
type('');

// The router has a model, and says why it has no commands.
assert.match(drawn('driveScript.made.routerTune("router", {}, () => {})').text, /has no \/ commands/);
console.log('Commands and the model of an agent work');
process.exit(0);
