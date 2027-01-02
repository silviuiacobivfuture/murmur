// Limits of agents, rules that end by themselves, and what agents used. The server is
// imitated. `murmur-window/tests/limits.rs` does the same in the window.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { counted, quiet } from './quiet.mjs';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) {
    assert.ok(!name.startsWith('on'), `browsers block ${name} as an attribute`);
    this.attributes[name] = value;
  }
  getAttribute(name) { return this.attributes[name]; }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  focus() {}
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join(' ').replace(/\s+/g, ' '); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const agent = (name) => ({ name, title: '', status: 'idle', folder: `/${name}`, activity: '', since: 1, policy: { policy: 'ask', source: 'default' } });
const machine = (n, name, human, agents, online = true) => ({ id: [n], name, online, is_this: n === 1, human, is_foreign: human !== 'ann', facts: null, round_trip_micros: null, queued: 0, agents });
const settings = { agents: [], projects: [], lacks: [], limits: [], timed: [] };
let reached = null;
const status = () => ({
  settings,
  version: '0.8.0', room: 'shop', pin_set: false, transfers: [], phones: [], questions: [], approvals: [], dialogs: [], changes: [], removed_talks: [], invitations: [], popups: 'simple', lead: null, password_set: true,
  humans: [{ name: 'ann', is_owner: true, is_you: true, machines: ['desk'] }, { name: 'bo', is_owner: false, is_you: false, machines: ['laptop'], chat: null }],
  machines: [{ ...machine(1, 'desk', 'ann', [agent('api')]), facts: { version: '0.9.0', limits: reached ? { api: { used: { minutes: 61, starts: 2 }, reached } } : {} } }, machine(2, 'laptop', 'bo', [], true)], rooms: [],
});
const id = (sequence, author = 2) => ({ author: [author], sequence });
const EVIL = '<img src=x onerror=alert(1)>';

const spent = { models: { m: { input: 10, output: 1500, cache_read: 0, cache_write: 0 } }, turns: 2, unknown: 1, since: 5, cost: { micros: 1230000, unsure: true } };
const used = {
  agents: [{ agent: { agent: 'api', machine: 'desk' }, used: spent, context: { tokens: { input: 50000 }, model: 'm', window: 200000, at: 5 } }],
  gone: { turns: 0 }, tasks: [[EVIL, spent]], projects: [], room: spent, missing: ['laptop'],
};
let refused = null;
const asked = [];
const answers = {
  status: () => [200, { now: Date.now(), phone: null, unlocked: true, here: false, problems: [], status: status() }],
  history: () => [200, []], inbox: () => [200, { items: [], more: false }],
  'asks/limits': (sent) => {
    if (sent.ask === 'used') return [200, used];
    asked.push(sent);
    return refused || [204];
  },
  'asks/change': (sent) => {
    asked.push(sent);
    return sent.ask === 'preview' ? [200, { reply: 'outcome', flows: [], notes: [], loosens: false, guarded: true, seen: 's' }] : [204];
  },
};
const fetch = async (path, { body }) => {
  const [, name] = /^\/api\/(?:[0-9a-f]{32}\/)?([\w/]+)/.exec(path);
  await new Promise((ok) => { setTimeout(ok, 2); });
  const [code, reply] = (answers[name] || (() => [204]))(body && JSON.parse(body));
  return { status: code, ok: code < 300, headers: { get: () => null }, text: async () => (reply ? JSON.stringify(reply) : '') };
};
const context = vm.createContext({
  Node, URL, console, fetch: counted(fetch), AbortSignal: {}, setInterval() {}, clearTimeout, structuredClone,
  document: {
    hidden: false, hasFocus: () => true, createElement: (tag) => Object.assign(new Node(), { tag }), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: () => new Node(), addEventListener() {},
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(), querySelector: () => ({}), activeElement: { nodeName: 'BODY' },
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', href: 'https://desk.example/', pathname: '/' },
  history: { state: null, pushState() {}, replaceState() {}, back() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
context.setTimeout = (then, millis = 0) => millis < 1000 && setTimeout(then, millis);
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n');
const run = (code) => vm.runInContext(code, context);
run(listed('src/assets.rs'));
context.document.getElementById = (name) => (['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
run(`(() => { ${listed('src/chat.rs')} })()`);
run(`(() => { ${listed('src/work_limits.rs')}\n globalThis.part = { noticeCard, limitsPart, limitWords, agentLimits, usedPart, agentUsed, timedLines, openLimits, openTimed, endOf, laterFacts }; })()`);

const settled = () => quiet(12);
const now = async () => {
  context.now_status = status();
  run('applyStatus({ now: Date.now(), phone: null, unlocked: true, here: false, problems: [], status: now_status }); state.phase = "ready"; state.connection = "online"');
  await settled();
};
const draw = (code) => run(`h('div', null, ${code})`);
const has = (node, ...texts) => { for (const text of texts) assert.ok(node.text.includes(text), `${text} in ${node.text}`); };
const hasNot = (node, ...texts) => { for (const text of texts) assert.ok(!node.text.includes(text), `no ${text} in ${node.text}`); };
const buttons = (node) => node.find((one) => one.tag === 'button' || one.attributes.type === 'button');
const button = (node, label) => buttons(node).filter((one) => one.attributes['aria-label'] === label || one.text.trim() === label).at(-1) || assert.fail(`no button ${label} in ${node.text}`);
const press = (node, label) => button(node, label).onclick({ currentTarget: new Node() });
const field = (node, name) => node.find((one) => one.attributes.id === name)[0] || assert.fail(`no field ${name}`);
const write = (name, value) => field(sheet(), name).oninput({ target: { value } });
const sheet = () => draw('state.overlay.view(state.overlay)');
const isOff = (node, label) => button(node, label).attributes['aria-disabled'] === 'true';

await now();

const api = { agent: 'api', machine: 'desk' };
const at_ = (limit, more) => ({ agent: 'api', limit, most: 60, used: 61, since: Date.now(), works: false, waits: 2, ...more });

// Without a limit it says so, and nothing is asked.
has(draw('part.limitsPart()'), 'Nothing is limited.', 'Only you can set limits, never an agent.');
assert.equal(run('part.limitWords()'), 'No limit');

// A number, off and nothing are three things. What is wrong cannot be saved.
settings.limits = [{ of: 'room', limits: { minutes: 60, week: 0 } }];
await now();
has(draw('part.limitsPart()'), 'Minutes without a word from you: 60', 'Claude usage in a week, in percent: no limit');
run("part.openLimits('room')");
assert.ok(isOff(sheet(), 'Save'));
write('limit-minutes', 'soon');
assert.ok(isOff(sheet(), 'Save'));
has(sheet(), 'Write a number from 1 to 10080, or off');
write('limit-minutes', '');
write('limit-starts', '5');
write('limit-five_hour', 'OFF');
press(sheet(), 'Save');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'set', of: 'room', limits: { starts: 5, five_hour: 0, week: 0 } });
run('part.openLimits({ agent: { agent: "api", machine: "desk" } })');
hasNot(sheet(), 'Agents that work at once');
run('state.overlay = null');

// The card says which limit, and both ways on.
reached = at_('minutes');
await now();
context.a_limit = { kind: 'limit', notice: { agent: api, reached, leads: true } };
const card = () => draw('part.noticeCard(a_limit)');
has(card(), 'stopped. It reached its limit of 60 minutes of work.', 'Nothing was ended.', '2 messages wait for it.', 'It is the lead');
assert.equal(run('part.limitWords()'), '1 agent waits at a limit · Some limits are set');
press(card(), 'Go on once');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'go_on', agent: api, limit: 'minutes' });
press(card(), 'Change the limit');
has(sheet(), 'Limits for each agent of this room');
run('state.overlay = null');
has(draw("part.agentLimits('api@desk')"), '61 minutes of work, 2 subagents');
assert.equal(draw("part.agentLimits('api@desk')").find((one) => one.attributes['aria-label'] === 'Change the limits for api@desk').length, 1);

// A rule says that it ends, and both answers.
const rule = { id: id(9), of: 'room', policy: 'auto', ends: { after: { minutes: 120 } }, since: 1, at: Date.now() + 60000 };
context.a_rule = { kind: 'rule', notice: { rule } };
has(draw('part.noticeCard(a_rule)'), 'A rule ends soon', 'between the agents of the room arrive at once');
press(draw('part.noticeCard(a_rule)'), 'Let it end');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'seen', rule: id(9) });
press(draw('part.noticeCard(a_rule)'), 'Keep it');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'preview', change: { change: 'approval', of: 'room', policy: 'auto' } });
context.a_rule = { kind: 'rule', notice: { rule, ended: Date.now() } };
press(draw('part.noticeCard(a_rule)'), 'Set it again');
write('timed-after', 'soon');
assert.ok(isOff(sheet(), 'Go on'));
write('timed-after', '90m');
press(sheet(), 'Go on');
await settled();
assert.deepEqual(asked.at(-1), { ask: 'preview', change: { change: 'timed', of: 'room', policy: 'auto', ends: { after: { minutes: 90 } } } });
for (const [edit, isGood] of [
  [{ way: 'after', after: '0m' }, false], [{ way: 'after', after: '400d' }, false], [{ way: 'at', at: '2001-01-01T10:00' }, false], [{ way: 'at', at: '' }, false],
  [{ way: 'task', task: null }, false], [{ way: 'task', task: 'SHOP-7' }, true],
]) {
  context.an_end = edit;
  assert.equal(Boolean(run('part.endOf(an_end)').ends), isGood, JSON.stringify(edit));
}
settings.timed = [rule];
await now();
has(draw("part.timedLines('room')"), 'Then what was set before counts again.', 'Set for a time');
// A machine has its own, and not that of the room.
has(draw("part.timedLines({ machine: 'desk' })"), 'Set for a time');
assert.ok(!draw("part.timedLines({ machine: 'desk' })").text.includes('Then what was set before'));

// Money is always called an estimate, and a name is only text.
run('state.overlay = null');
draw('part.usedPart()');
await settled();
const all = draw('part.usedPart()');
has(all, '1.5 k written', '1 turn without a number.', '50 k of 200 k, 25 percent', 'Estimate of Claude Code: about $1.23. One of its models has no known price.', 'On a plan you do not pay this amount.', 'The numbers of laptop are missing.');
assert.equal(all.find((one) => one.tag === 'img').length, 0);
has(draw("part.agentUsed('api@desk')"), 'Context', 'Estimate of Claude Code');
