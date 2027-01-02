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
  Node, URL, crypto, console, fetch: counted(fetch), AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout,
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
      facts: { starts: { now: [], asked_for: [] }, tunes: { api: { tune: { model: 'sonnet' }, mark: 1 } },
        subagents: { api: [{ id: 'a1', kind: 'Explore', task: 'Look', doing: '', since: now }] }, ended_subagents: {} } },
    { id: [2], name: 'laptop', online: true, is_this: false, is_foreign: true, human: 'bob', agents: [agent('web')], facts: { subagents: {} } },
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

// The router has a model, and says why it has no commands.
assert.match(drawn('driveScript.made.routerTune("router", {}, () => {})').text, /has no \/ commands/);
console.log('Commands and the model of an agent work');
process.exit(0);
