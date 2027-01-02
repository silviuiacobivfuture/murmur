// The rows for new agents on the page, the first start on a machine with one yes, and the
// short ways of `ways.rs`. The daemon is imitated.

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
answers.explain = ({ code }) => [200, code === 'start.folder' ? { code, meaning: 'It may not be used.', steps: ['Allow it.', 'Choose another one.'] } : null];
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
// What the page asks about an error is not what the Human sends.
const sent = () => asked.splice(0).filter(([name, body]) => name !== 'explain' && !(name === 'asks/share' && body.ask === 'show'));


const agent = (name) => ({ name, title: '', activity: '', folder: '/w', since: 5, status: 'idle', policy: { policy: 'ask', source: 'default' } });
const answer = (id, name, more = {}) => ({ id, name, since: Date.now() - 60000, ...more });
context.given = {
  room: 'home', version: '0.4.0', problems: [], transfers: [], phones: [], approvals: [], questions: [], lead: null, pin_set: false,
  machines: [
    { id: [1], name: 'desk', online: true, is_this: true, agents: [agent('api')], facts: { subagents: {}, starts: { now: [], agents: [], asked_for: [answer('x', 'never', { answer: 'no' })] } } },
    { id: [2], name: 'laptop', online: true, is_this: false, is_foreign: true, human: 'bob', agents: [agent('web')],
      facts: { subagents: {}, starts: { now: [], agents: [], asked_for: [answer('a', 'texts'), answer('b', 'translator', { answer: 'yes' }), answer('c', 'tests', { answer: 'no' })] } } },
  ],
  settings: { tasks: false, lacks: [], agents: [], projects: [] }, tasks: [], plane: null,
};
run('state.phase = "ready"; state.connection = "online"; state.status = given; state.unlocked = true');
vm.runInContext(`(() => { ${text(listed('src/chat.rs'))} })()`, context);
vm.runInContext(`(() => { ${text(listed('src/agents.rs'))} })()`, context);

// Each wish to somebody else says what became of it, and nobody decides that here.
const all = drawn('agentScript.made.overviewView()').text;
assert.match(all, /You asked bob for an agent.*texts.*It waits for their answer/);
assert.match(all, /bob said yes.*translator.*The agent appears here when it is in the room/);
assert.match(all, /bob said no.*tests.*No agent starts/);
// One's own machine does not ask its Human.
assert.ok(!all.includes('never'));

// One line has no marks of Markdown.
context.words = '**Begin** with `the list`.';
const plain = run('chat.made.plainText(words)');
assert.ok(!/[*`]/.test(plain) && plain.startsWith('Begin with the list'), plain);

// The folder comes first. What it needs is said there, and one press allows it and starts.
vm.runInContext(`(() => { ${text(listed('src/ways.rs'))} })()`, context);
const folder = (name, allowed) => ({ path: `/home/dev/${name}`, name, trusted: true, allowed });
const place = (more = {}) => ({
  allowed: false, is_paused: false, folders: { any: false, list: [] }, terms: ['Your phone can start Claude on desk.', 'Agents can start only where they worked.', 'It has your rights.'],
  terms_any: ['Agents can start in every folder of this computer.'], background: true, home: '/home/dev', recent: [folder('shop', false), folder('site', true)], ...more,
});
const sheet = () => run("h('div', null, state.overlay.view(state.overlay))");
const open = async (more) => {
  answers['asks/start'] = ({ ask }) => [200, ask === 'look' ? place(more) : { id: 's1' }];
  run('given.pin_set = true; state.unlocked = true; state.overlay = null; agentScript.made.openNewAgent()');
  await settled();
  sent();
};
const row = (name) => sheet().all.find((node) => node.attributes.role === 'radio' && node.text.includes(name));
await open();
assert.match(sheet().text, /Folder.*Name.*Allow starts on desk\?.*Your phone can start Claude on desk/);
assert.ok(!buttons(sheet()).includes('Start agent'));
row('shop').onclick();
assert.match(sheet().text, /Agents can start in \/home\/dev\/shop, in everything inside, and where your agents worked before/);
assert.match(sheet().text, /It has your rights/);
assert.deepEqual(sent(), [], 'a folder alone opens nothing');
let tries = 0;
answers['asks/control'] = ({ password }) => {
  tries += 1;
  return password === 'right' ? [200, { parts: [{ part: 'starts' }] }] : [400, { code: 'proof.password', message: 'it wants the password', why: 'w', fix: 'f' }];
};
press(sheet(), 'Allow and start');
await settled();
assert.equal(sent().filter(([, { ask }]) => ask === 'new').length, 0, 'without a yes nothing starts');
assert.match(find(sheet(), 'Allow and start').attributes['data-tip'], /Type your murmur password/);
write(sheet(), 'start-password', 'right');
press(sheet(), 'Allow and start');
await settled();
const [[, yes], [, start]] = sent();
assert.deepEqual([tries, yes.parts, yes.folders, start.ask, start.agent.folder], [2, ['starts'], { any: false, list: ['/home/dev/shop'] }, 'new', '/home/dev/shop']);
// A refusal of the yes starts nothing and says why.
answers['asks/control'] = () => [200, { parts: [{ part: 'starts', problem: { code: 'start.folder', message: 'the folder is gone', why: 'w', fix: 'f' } }] }];
await open({ allowed: true });
row('shop').onclick();
assert.match(sheet().text, /Allow this folder\?.*Agents can also start in/);
press(sheet(), 'Allow and start');
await settled();
assert.deepEqual(sent().map(([, { ask }]) => ask), ['permit']);
assert.match(sheet().text, /the folder is gone/);
// What is allowed needs no yes.
row('site').onclick();
assert.ok(buttons(sheet()).includes('Start agent') && !sheet().text.includes('Allow this folder?'));
// A machine that does not trust this one says no folders, so the yes comes first.
await open({ home: '', recent: [] });
assert.ok(buttons(sheet()).includes('Allow it') && !sheet().text.includes('Choose another folder'));

// The folders that were allowed go one by one, and a pause opens nothing again.
answers['asks/control'] = () => [200, { parts: [{ part: 'starts' }] }];
await open({ allowed: true, folders: { any: true, list: ['/srv/one', '/srv/two'] } });
run("agentScript.made.openFolders('desk')");
await settled();
sent();
assert.match(sheet().text, /Where agents can start on desk.*Every folder.*\/srv\/one.*\/srv\/two/);
press(sheet(), 'Remove /srv/one');
await settled();
const [[, less], [, again]] = sent();
assert.deepEqual([less.allowed, less.parts, less.folders, again.ask], [true, ['starts'], { any: true, list: ['/srv/two'] }, 'look']);
press(sheet(), 'Turn off: every folder');
await settled();
assert.deepEqual(sent()[0][1].folders, { any: false, list: ['/srv/one', '/srv/two'] });
// One more comes in by its path, next to those that are there.
answers['asks/start'] = () => [200, place({ allowed: true, folders: { any: false, list: ['/srv/one'] } })];
run("agentScript.made.openFolders('desk')");
await settled();
sent();
write(sheet(), 'folders-typed', 'shop');
assert.match(find(sheet(), 'Allow this folder').attributes['data-tip'], /Begin with/);
write(sheet(), 'folders-typed', '/srv/two');
press(sheet(), 'Allow this folder');
await settled();
assert.deepEqual(sent()[0][1].folders, { any: false, list: ['/srv/one', '/srv/two'] });
answers['asks/start'] = () => [200, place({ allowed: true, is_paused: true, folders: { any: false, list: ['/srv/one'] } })];
run("agentScript.made.openFolders('desk')");
await settled();
assert.match(sheet().text, /desk does not start agents now/);
assert.ok(!buttons(sheet()).some((name) => name.startsWith('Remove')));
run('state.overlay = null');
sent();

// A text for the clipboard, with the keys of this machine.
answers['asks/control'] = () => [200, { local: { keys: { installed: true, loaded: true, keys: [{ action: 'paste', keys: 'Super+Alt+Shift+V' }] } } }];
answers.clip = () => [400, { code: 'clipboard.full', message: 'there is no room', why: 'w', fix: 'f' }];
run('state.overlay = null; ways.made.openText()');
sheet();
await settled();
assert.match(sheet().text, /On desk, press Super\+Alt\+Shift\+V to paste it/);
assert.match(find(sheet(), 'Share').attributes['data-tip'], /Write or paste a text first/);
write(sheet(), 'shared-text', 'https://shop.example');
sent();
press(sheet(), 'Share');
await settled();
assert.deepEqual(sent(), [['clip', { text: 'https://shop.example' }]]);
assert.match(sheet().text, /there is no room/);
assert.equal(byId(sheet(), 'shared-text').value ?? byId(sheet(), 'shared-text').attributes.value, 'https://shop.example');
answers.clip = () => [204];
press(sheet(), 'Share');
await settled();
assert.equal(run('state.overlay'), null);

// An agent that stopped goes on with one press, and what is written to it stays.
run(`state.status.machines[0].facts.turns = { api: { end: { error: { kind: 'rate_limit', until: 'resets 3pm' } }, at: 5 } }`);
assert.match(run("stoppedOf(machines()[0], machines()[0].agents[0]).about"), /Claude says: resets 3pm/);
const going = () => run("h('div', null, ways.made.goOnPart('api@desk'))");
sent();
press(going(), 'Go on: api on desk');
assert.match(find(going(), 'Go on: api on desk').text, /Asked it to go on/);
await settled();
assert.deepEqual(sent().map(([path, { to, text: said }]) => [path, to, said]), [['send', 'api@desk', 'Go on where you stopped.']]);
assert.ok(!going().text.includes('did not go on'));
run('var clock = Date.now; Date.now = () => clock() + 31000');
assert.match(going().text, /did not go on\. Look at its window.*Go on/);
run('Date.now = clock');
// Words do not help somebody who is signed out.
run(`state.status.machines[0].facts.turns.api = { end: { error: { kind: 'authentication_failed' } }, at: 9 }`);
assert.equal(run("ways.made.goOnPart('api@desk')"), null);

// What an error means is asked for once, and one without an entry has no button.
const told = (code) => run(`h('div', null, ways.made.explainPart('${code}'))`);
told('start.folder');
told('a.b');
await settled();
assert.equal(told('a.b').text, '');
press(told('start.folder'), 'More about this');
assert.match(told('start.folder').text, /It may not be used\..*Allow it\..*Choose another one\./);
assert.equal(asked.filter(([path]) => path === 'explain').filter(([, { code }]) => code === 'a.b').length, 1);
console.log('The rows for new agents and the short ways work');
process.exit(0);
