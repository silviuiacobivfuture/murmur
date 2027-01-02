// The rows for new agents on the page: what others answered, and words of subagents in
// one line. The daemon is imitated.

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
const answers = {};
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
const answer = (id, name, more = {}) => ({ id, name, since: Date.now() - 60000, ...more });
context.given = {
  room: 'home', version: '0.4.0', problems: [], transfers: [], phones: [], approvals: [], questions: [], lead: null, pin_set: false,
  machines: [
    { id: [1], name: 'desk', online: true, is_this: true, agents: [agent('api')], facts: { subagents: {}, starts: { now: [], asked_for: [answer('x', 'never', { answer: 'no' })] } } },
    { id: [2], name: 'laptop', online: true, is_this: false, is_foreign: true, human: 'bob', agents: [agent('web')],
      facts: { subagents: {}, starts: { now: [], asked_for: [answer('a', 'texts'), answer('b', 'translator', { answer: 'yes' }), answer('c', 'tests', { answer: 'no' })] } } },
  ],
  settings: { tasks: false, lacks: [], agents: [], projects: [] }, tasks: [], plane: null,
};
run('state.phase = "ready"; state.connection = "online"; state.status = given; state.unlocked = true');
answers.status = () => [204];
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
console.log('The rows for new agents work');
process.exit(0);
