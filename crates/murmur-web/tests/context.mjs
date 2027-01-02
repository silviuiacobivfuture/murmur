// The editor for the texts that tell agents how to work: writing, the help of Claude,
// what counts, versions, and proposals to and from others. The daemon is imitated.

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


const agent = (name, more) => ({ name, title: '', status: 'idle', policy: { policy: 'ask', source: 'default' }, ...more });
const status = {
  room: 'home', version: '0.4.0', problems: [], transfers: [], phones: [], approvals: [], questions: [], lead: null, pin_set: false,
  machines: [
    { id: [1], name: 'desk', online: true, is_this: true, agents: [agent('api'), agent('docs', { status: 'offline' })] },
    { id: [2], name: 'laptop', online: true, is_this: false, is_foreign: true, human: 'bob', agents: [agent('web')] },
  ],
  settings: { tasks: false, lacks: [], agents: [], projects: [], rules: { text: '' } }, tasks: [], plane: null,
};
context.given = structuredClone(status);
run('state.phase = "ready"; state.connection = "online"; state.status = given; state.unlocked = true');
answers.status = () => [200, { now: Date.now(), phone: 'p', unlocked: true, problems: [], status }];
answers.inbox = () => [200, { items: [], more: false }];
answers.history = () => [200, []];

// What the daemon keeps.
const kept = { global: [['g2', 'Be brief.\nAsk early.'], ['g1', 'Be brief.']], room: [['r1', 'Prices are in cents.']], 'api@desk': [], 'web@laptop': [] };
let proposals = [];
let refuse = null;
let shared = false;
const nameOfText = (of) => (of.agent ? `${of.agent.agent}@${of.agent.machine}` : of);
const isOpen = ({ ask }) => ['show', 'as_read', 'proposals', 'stop_help'].includes(ask);
answers['asks/context'] = (body) => {
  const { ask, of } = body;
  if (refuse && !isOpen(body)) {
    const failure = refuse;
    refuse = null;
    return [400, failure];
  }
  if (ask === 'show') {
    const name = nameOfText(of);
    const isTheirs = name === 'web@laptop';
    const versions = isTheirs && !shared ? [] : kept[name].map(([id, text]) => ({ id, text, by: 'human', machine: 'desk', at: 5 }));
    return [200, { is: 'text', of, versions, most: 4000, may_write: !isTheirs, shared, subagents: false, notes: [] }];
  }
  if (ask === 'as_read') return [200, { is: 'read', intro: '', parts: [{ key: 'global', text: 'Be brief.', cut: false, mark: '1' }, { key: 'room', text: 'Prices are in cents.', cut: false, mark: '1' }], subagents: false, notes: [] }];
  if (ask === 'proposals') return [200, { is: 'proposals', proposals }];
  if (ask === 'help') return [200, { is: 'help', text: 'Be brief.\nAsk before you push.', note: 'I <b>changed</b> one line.', machine: 'desk' }];
  if (ask === 'set') kept[nameOfText(of)].unshift([`n${kept[nameOfText(of)].length}`, body.text]);
  return [204];
};
const changes = () => sent().filter(([name, body]) => name === 'asks/context' && !isOpen(body)).map(([, body]) => body);
vm.runInContext(`(() => {\n${text(listed('src/context.rs'))}\n;globalThis.inside = { foldedDiff, whenItCounts }; })()`, context);
const { inside } = context;
const view = () => drawn('contextScript.made.contextView()');
const open = async (of, tab) => {
  context.wanted = of;
  context.tab = tab;
  run('contextScript.made.openContext(wanted, tab)');
  await settled();
  sent();
};

// `kit/diff.rs` of the window has the same ones.
const signs = (before, after) => inside.foldedDiff(before, after).map((one) => one.join('')).join('|');
assert.equal(signs('a\nb\nc', 'a\nx\nc'), ' a|-b|+x| c');
assert.equal(signs('', 'a\nb'), '+a|+b');
assert.equal(signs('a', ''), '-a');
assert.equal(signs('a\nb\nc\nd\ne', 'a\nb\nc\nd\nx'), '=3| d|-e|+x');
assert.equal(signs('a\nb\nc', 'a\nb\nc\nd'), '=2| c|+d');
assert.equal(signs('a\nb\nc', 'x\nb\nc'), '-a|+x| b| c');
assert.equal(signs('a\nb', 'a\nb'), '=2');

// Who hears of it now, and who at the next start.
assert.equal(inside.whenItCounts('global'), '1 agent hears it on the next turn. 1 agent gets it at the next start.');
assert.equal(inside.whenItCounts({ agent: { agent: 'docs', machine: 'desk' } }), 'The agent gets it at its next start.');

// Written by hand, and saved over the version that was seen.
await open('global');
assert.equal(byId(view(), 'text-field').value, 'Be brief.\nAsk early.');
assert.match(view().text, /Saved/);
write(view(), 'text-field', 'Be brief.\nAsk late.');
assert.match(view().text, /Not saved/);
assert.ok(run('contextScript.made.hasUnsaved()'));
press(view(), 'Save');
await settled();
assert.deepEqual(changes(), [{ ask: 'set', from: 'user', of: 'global', text: 'Be brief.\nAsk late.', over: 'g2' }]);
assert.match(view().text, /Saved/);

// Another machine was faster: both are there to compare, and nothing is lost.
write(view(), 'text-field', 'Mine.');
kept.global.unshift(['x9', 'Theirs.']);
refuse = { code: 'context.changed', message: 'm', why: 'w', fix: 'f' };
press(view(), 'Save');
await settled();
assert.match(view().text, /saved another text on desk meanwhile/);
assert.equal(byId(view(), 'text-field').value, 'Mine.');
sent();
press(view(), 'Keep mine');
await settled();
assert.equal(changes()[0].over, 'x9');
write(view(), 'text-field', 'x'.repeat(4001));
assert.match(view().text, /Too long: 4001 of 4000/);
assert.ok(!find(view(), 'Save').onclick || find(view(), 'Save').attributes['aria-disabled']);
write(view(), 'text-field', 'Mine.');

// Claude proposes, and nothing is saved before the Human does.
await open('global', 'claude');
write(view(), 'text-wish', 'Say when to push');
press(view(), 'Ask Claude');
await settled();
const [help] = changes();
assert.deepEqual([help.ask, help.of, help.wish, help.text, help.facts, help.folder], ['help', 'global', 'Say when to push', 'Mine.', true, false]);
assert.match(view().text, /I <b>changed<\/b> one line\./);
// It is in view, so no note says it again.
assert.ok(!run('notices.done && /Claude proposed/.test(notices.done.text)'));
press(view(), 'Use this text');
assert.equal(byId(view(), 'text-field').value, 'Be brief.\nAsk before you push.');
assert.deepEqual(changes(), []);
press(drawn('undoLine()'), 'Undo');
assert.equal(byId(view(), 'text-field').value, 'Mine.');

// All of what one agent gets, in the order in which it counts.
await open('room', 'counts');
assert.match(view().text, /For all agents.*For this room.*open in the editor.*For this agent.*Nothing written.*counts most/);
press(view(), 'Read the text for all agents');
assert.match(view().text, /Be brief\./);

// A proposal of an agent is only text, and can be changed before the yes.
const own = { agent: 'api', machine: 'desk' };
proposals = [{
  id: { author: [7], sequence: 1 }, of: { agent: own }, by: { agent: 'api' }, machine: 'desk', human: null, at: 5, way: 'add', text: 'Test.', why: 'I <i>forgot</i> it.',
  now: '', result: 'Test.', over: '', is_yours: true, answer: null,
}];
await open({ agent: own }, 'proposals');
assert.match(view().text, /api@desk proposes something more.*I <i>forgot<\/i> it\..*An agent wrote this/);
press(view(), 'Accept it');
await settled();
const [yes] = changes();
assert.deepEqual([yes.ask, yes.over, yes.text ?? null], ['accept', '', null]);

// The agent of somebody else: only a proposal, with a reason.
proposals = [];
await open({ agent: { agent: 'web', machine: 'laptop' } });
assert.match(view().text, /bob does not show the text/);
assert.ok(!buttons(view()).includes('Save'));
write(view(), 'text-propose', 'Answer in English.');
write(view(), 'text-why', 'I read no French.');
press(view(), 'Send it to bob');
await settled();
const [asks] = changes();
assert.deepEqual([asks.ask, asks.way, asks.text, asks.why], ['propose', 'add', 'Answer in English.', 'I read no French.']);
shared = true;
kept['web@laptop'] = [['w1', 'Speak French.']];
await open({ agent: { agent: 'web', machine: 'laptop' } });
assert.match(view().text, /Speak French\./);
console.log('The editor for the texts works');
process.exit(0);
