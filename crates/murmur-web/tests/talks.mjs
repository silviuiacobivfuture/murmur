// The list of chats: what each entry says, its menu, and agents that were removed.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  hasAttribute(name) { return name in this.attributes; }
  addEventListener() {}
  getBoundingClientRect() { return { left: 7, right: 200, top: 30, bottom: 90 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  select() {}
  closest() { return this.attributes['data-drop'] ? this : null; }
  focus() { context.focused = this; }
  contains() { return false; }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(''); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
const stored = new Map();
const storage = { getItem: (name) => stored.get(name) ?? null, setItem: (name, value) => stored.set(name, value), removeItem: (name) => stored.delete(name) };
const ROOM = 'a'.repeat(32);
const agent = (name, more = {}) => ({ name, title: '', status: 'idle', folder: `/${name}`, activity: '', since: 1, policy: { policy: 'ask', source: 'default' }, ...more });
const desk = { id: [1], name: 'desk', online: true, is_this: true, facts: { version: '0.6.0', restartable: [], subagents: {}, turns: {} }, round_trip_micros: null, queued: 0, agents: [agent('api', { status: 'working' }), agent('web', { status: 'offline', since: Date.now() - 400 * 864e5 }), agent('docs')] };
const laptop = { id: [2], name: 'laptop', online: false, facts: { version: '0.6.0', restartable: [] }, round_trip_micros: null, queued: 0, agents: [agent('texts')] };
const status = {
  version: '0.6.0', room: 'home', pin_set: false, transfers: [], phones: [], questions: [], approvals: [], changes: [], removed_talks: [], humans: [], invitations: [], popups: 'simple', lead: null,
  machines: [desk, laptop], rooms: [{ id: ROOM, name: 'home', owner: null, is_own: true, is_shown: true, has_page: true, machines: 1, online: 1, waiting: 0, agents: [], pin_set: false }],
  settings: { agents: [{ agent: { agent: 'api', machine: 'desk' }, roles: ['worker', 'reviewer'], project: 'SHOP', counts: true }], projects: [], lacks: [] },
  tasks: [{ key: 'SHOP-12', title: 'Pay by card', project: 'SHOP', state: 'in_work', marks: [], worker: null, reviewer: null, since: 1, sent: true, seen: '' }],
};
const asked = [];
const replies = {
  status: () => [200, { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status }], inbox: () => [200, { items: [], more: false }],
  history: () => [200, context.given.items ? context.given.items.toReversed() : []],
};
const fetch = async (path, { body }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '').split('?')[0];
  if (body && name !== 'passes' && name !== 'asks/share' && name !== 'read') asked.push([name, JSON.parse(body)]);
  const [code, reply] = (replies[name] || (() => [200, null]))();
  return { status: code, ok: code < 300, headers: { get: () => null }, text: async () => JSON.stringify(reply) };
};
const heard = {};
const context = vm.createContext({
  Node, URL, console, fetch, AbortSignal: {}, setInterval() {}, setTimeout: () => 0, clearTimeout,
  document: {
    hidden: false, execCommand: () => heard.copy.at(-1)({ clipboardData: { setData: (kind, text) => { context.copied = text; } }, preventDefault() {}, stopImmediatePropagation() {} }), removeEventListener() {}, activeElement: new Node(), addEventListener: (name, act) => { (heard[name] ||= []).push(act); }, querySelector: () => null, querySelectorAll: () => [],
    createElement: (tag) => Object.assign(new Node(), { tag }), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: () => new Node(),
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(), head: new Node(),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage, localStorage: storage, innerWidth: 1280,
});
context.window = context;
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const code = (paths) => paths.map((path) => fs.readFileSync(path, 'utf8')).join('\n');
// The last one starts the page, which needs a whole browser.
vm.runInContext(`${code(listed('src/assets.rs').slice(0, -1))}\nfunction draw() {}`, context);
vm.runInContext(`(() => { ${code(listed('src/chat.rs'))} })()`, context);
const run = (text) => vm.runInContext(text, context);

const NOW = Date.now();
const plain = (value) => JSON.parse(JSON.stringify(value));
const entry = (n, event, more = {}) => ({ id: { author: [1], sequence: n }, machine: 'desk', timestamp: { millis: NOW - 100000 + n * 1000, counter: 0 }, state: null, reason: null, taken_back: false, event, ...more });
const write = (n, to, text, state = 'delivered') => entry(n, { message: { from: 'user', to: { agent: to, machine: 'desk' }, machine: [1], group: null, text, attachments: [], reply_to: null, hops: 0 } }, { state });
const show = (items) => {
  context.given = { status, items };
  run(`Object.assign(state, { connection: 'online', phase: 'ready', view: 'Messages', status: given.status, overlay: null, menu: null }); here.id = '${ROOM}'; notices.done = null;
    forgetHistory(); absorb(null, given.items.toReversed(), 200); sortThreads(); talk.withRemoved = true`);
};
const row = (who) => run(`conversationRow('${who}')`);
const buttons = (node) => node.find((one) => one.tag === 'button');

// Each entry says who, where, what for and what it does now, in words.
show([write(1, 'docs', 'Look at it'), write(2, 'old', 'Are you there?')]);
assert.equal(row('api@desk').attributes['aria-label'], 'api, api@desk, Working, worker, reviewer, SHOP');
for (const word of ['api', 'desk', 'home', 'worker, reviewer', 'SHOP', 'Working']) assert.ok(row('api@desk').text.includes(word), word);
assert.match(row('docs@desk').text, /Ready.*You: Look at it/);
assert.match(row('web@desk').text, /Offline since \d+ \w+$/);
assert.match(row('texts@laptop').text, /laptophomeOffline$/);
assert.match(row('@all').text, /Whole room: home.*@all.*4 agents/);
assert.doesNotMatch(['api@desk', 'web@desk', 'texts@laptop', '@all'].map((who) => row(who).text).join(), /No messages yet/);
// What can be cut has its whole text in a tip.
for (const one of row('api@desk').find(({ attributes }) => /at fact|cut role|cut project/.test(attributes.class))) assert.ok(one.attributes['data-tip'].includes(one.text), one.text);
status.questions = [{ id: { author: [1], sequence: 90 }, machine: 'desk', timestamp: { millis: NOW, counter: 0 }, event: { question: { from: 'docs', text: 'Blue or red?', choices: [] } } }];
show([write(1, 'docs', 'Look at it'), write(2, 'old', 'Are you there?')]);
assert.match(row('docs@desk').text, /Waiting for you/);
status.questions = [];

// A right click, the menu key and the button open the same entries.
show([write(1, 'docs', 'Look at it'), write(2, 'old', 'Are you there?')]);
const clicked = (who, more = {}) => {
  const target = row(who);
  let isStopped = false;
  heard.contextmenu.forEach((act) => act({ target, clientX: 50, clientY: 60, pointerType: 'mouse', preventDefault() { isStopped = true; }, ...more }));
  const menu = plain(run('state.menu && { at: state.menu.at, names: state.menu.options.map(([name]) => name) }'));
  return { target, menu, isStopped };
};
const byPointer = clicked('docs@desk');
assert.deepEqual(byPointer.menu.at, { left: 50, right: 50, top: 60, bottom: 60 });
assert.ok(byPointer.isStopped);
assert.deepEqual(byPointer.menu.names, ['Open the chat', 'See its work', 'Open its settings', 'Model and effort', 'Compact', 'New conversation', 'Usage', 'Status', 'MCP servers', 'CLAUDE.md', 'Skills', 'Copy its address', 'Rename', 'Move to a room', 'Hide chat', 'Remove from the room']);
const byKey = clicked('docs@desk', { pointerType: '', clientX: 0, clientY: 0 });
assert.deepEqual(byKey.menu, { ...byPointer.menu, at: { left: 7, right: 200, top: 30, bottom: 90 } });
run("onKey({ key: 'Escape', preventDefault() {} })");
assert.equal(run('state.menu'), null);
assert.equal(context.focused, byKey.target);
run("openTalkMenu('docs@desk')");
assert.deepEqual(plain(run('state.menu.options.map(([name]) => name)')), byPointer.menu.names);
run('state.menu = null');
// A finger that rests lifts an agent. What cannot be lifted shows its menu at once.
run('press.isTaken = true');
assert.equal(clicked('docs@desk', { pointerType: 'touch' }).menu, null);
assert.deepEqual(clicked('old@desk', { pointerType: 'touch' }).menu.names, ['Open the chat', 'Copy its address', 'Hide chat']);
assert.deepEqual(clicked('@all').menu.names, ['Open the chat', 'Copy its address']);
clicked('docs@desk');
run("state.menu.choose('Copy its address'); state.menu = null");
assert.equal(context.copied, 'docs@desk');

// Nothing can be written to an agent that was removed, and each way says why.
const WHY = 'old was removed from this room. You can read the chat, but you cannot write to it.';
run("selectConversation('old@desk'); talk.drafts.set('old@desk', { ...newDraft(), text: 'Half a thought' })");
const block = run("composer('old@desk')");
assert.ok(block.text.includes(WHY) && block.text.includes('A new agent can go on with its work.') && block.text.includes('Start a new agent'), block.text);
assert.equal(block.find(({ tag }) => ['textarea', 'input'].includes(tag)).length, 0);
assert.deepEqual(buttons(block).map(({ text }) => text), ['Start a new agent', 'Copy the text']);
buttons(block)[1].onclick();
assert.equal(context.copied, 'Half a thought');
const refused = [
  "attach('old@desk', [{ name: 'a.png', size: 1, file: {} }])", "attachTo('old@desk')", "dropped({ files: [], items: [] }, 'old@desk')",
  ...['w', 'r', 'e'].map((key) => `onKey({ key: '${key}', preventDefault() {} })`), "onKey({ key: 'o', code: 'KeyO', altKey: true, preventDefault() {} })",
];
for (const way of refused) {
  run('notices.done = null');
  run(way);
  assert.equal(run('notices.done && notices.done.text'), WHY, way);
}
run('notices.done = null');
heard.paste.forEach((act) => act({}));
assert.equal(run('notices.done.text'), WHY);
assert.equal(run("draftFor('old@desk').text"), 'Half a thought');
assert.equal(run("draftFor('old@desk').files.length"), 0);
assert.match(run("h('div', null, conversationAbout('old@desk'))").text, /^Removed$/);
// One that is only offline still gets messages.
assert.equal(run("composer('texts@laptop')").find(({ tag }) => tag === 'textarea').length, 1);

// Why a message ended: the history tells a removal from a denial.
const gone = (n) => entry(n, { agent_dismissed: { machine: [1], agent: 'old' } });
const progress = (n, of, state = 'rejected') => entry(n, { progress: { message: { author: [1], sequence: of }, state } });
const list = (items) => {
  show(items);
  run("selectConversation('old@desk')");
  return run("isDrawing = false; h('div', null, chat.made.messageList('old@desk'))");
};
const FIRST = 'The agent was removed before it got this.';
const ended = list([write(1, 'old', 'One', 'rejected'), gone(2), progress(3, 1)]);
assert.ok(ended.text.includes(FIRST));
assert.ok(!/Denied/.test(ended.text));
assert.deepEqual(buttons(ended).filter(({ text, attributes }) => /Edit|Send again|Reply/.test(text + attributes['aria-label'])).length, 0);
const denied = [
  [write(1, 'old', 'One', 'rejected'), progress(2, 1), gone(3)],
  [write(1, 'old', 'One', 'rejected'), entry(2, { decision: { message: { author: [1], sequence: 1 }, allow: false } }), gone(3), progress(4, 1)],
  [gone(1), write(2, 'old', 'One', 'rejected'), progress(3, 2)],
  [write(1, 'old', 'One', 'rejected')],
];
for (const items of denied) {
  const { text } = list(items);
  assert.ok(text.includes('Denied, or blocked') && !text.includes(FIRST), text);
}

// Whose an agent is decides its look, and nothing else does.
const paul = { ...laptop, id: [3], name: 'paulpc', online: true, is_foreign: true, human: 'bo', agents: [agent('lead'), agent('shopper')] };
status.machines.push(paul);
status.lead = { agent: 'docs', machine: 'desk' };
show([write(1, 'docs', 'Ask web@desk and docs@desk and shopper@paulpc')]);
const lookIs = (...given) => run(`(({ of, icon, person }) => [of, icon, person].join(' '))(lookOf(${given.map((one) => JSON.stringify(one)).join()}))`);
assert.equal(lookIs('docs@desk'), 'lead CROWN ');
assert.equal(lookIs('web@desk'), 'own ROBOT ');
assert.equal(lookIs('shopper@paulpc'), 'guest USER bo');
// Its owner keeps the work, so the menu does not promise it.
assert.ok(run("chat.made.talkEntries('shopper@paulpc').some((one) => one && one.name === 'See its messages with others')"));
// Each agent has the colour that the daemon gave it, and keeps the sign of its kind.
const paintOf = (who) => run(`lookOf(${JSON.stringify(who)}).paint`);
assert.doesNotMatch(paintOf('docs@desk'), /hue-/);
status.machines[0].agents.forEach((agent, index) => { agent.hue = index; });
assert.match(paintOf('docs@desk'), /^whose of-lead hue-\d$/);
assert.notEqual(paintOf('docs@desk').slice(-1), paintOf('web@desk').slice(-1));
status.machines[0].agents.forEach((agent) => { delete agent.hue; });
assert.equal(lookIs(null), 'me USER ');
assert.equal(lookIs(null, 'bo'), 'guest USER bo');
assert.equal(lookIs('@all'), 'group USERS_THREE ');
assert.equal(lookIs('old@desk'), 'gone ROBOT ');
assert.equal(lookIs('old@desk', 'bo'), 'guest USER bo');
assert.equal(run("lookOfItem({ by_guest: 'bo' }, null).of"), 'shared');
assert.equal(run("lookOfItem({ other_human: 'bo' }, 'shopper@paulpc').of"), 'guest');
assert.ok(run('Object.values(WHOSE).every((name) => ICONS[name])'));
status.lead = { agent: 'lead', machine: 'paulpc' };
show([write(1, 'docs', 'Ask web@desk and lead@paulpc and shopper@paulpc')]);
// A lead of somebody else shows both: the crown, and whose it is.
assert.equal(lookIs('lead@paulpc'), 'lead CROWN bo');
assert.match(row('lead@paulpc').attributes.class, /whose of-lead/);
assert.ok(row('lead@paulpc').find(({ attributes }) => /of-guest owner/.test(attributes.class)).length === 1);
assert.match(row('lead@paulpc').attributes['aria-label'], /of bo/);
run("selectConversation('docs@desk')");
const said = run("isDrawing = false; h('div', null, chat.made.messageList('docs@desk'))");
assert.deepEqual(said.find(({ attributes }) => /^mention/.test(attributes.class)).map(({ attributes }) => /of-\w+/.exec(attributes.class)[0]), ['of-own', 'of-lead', 'of-guest']);
run("openTalkMenu('lead@paulpc', { from: null, at: {} })");
assert.match(run('state.menu.title()').find(({ attributes }) => /who-mark/.test(attributes.class))[0].attributes.class, /of-lead/);
run('state.menu = null');
assert.match(run("composer('lead@paulpc')").attributes.class, /who-edge whose of-lead/);
// No part of a chat paints that by itself. What a guest wrote in a shared room is the one exception.
const painted = ['views/conversations.js', 'views/composer.js', 'views/approvals.js', ...fs.readdirSync('page/chat').filter((name) => name.endsWith('.js')).map((name) => `chat/${name}`)];
for (const name of painted) {
  const text = fs.readFileSync(`page/${name}`, 'utf8');
  for (const [use] of text.matchAll(/(?:icon|badge|word|whoIcon|about)\([^)\n]*?'(?:agent|guest|human|peer|lead)'[,)]/g)) assert.fail(`${use} in ${name}`);
  assert.ok(!/class: [`'][^`'\n]*\b(?:agent|guest|human|peer|lead)\b[^-][^\n]*[`']/.test(text.replaceAll('agent-name', '')), name);
}
for (const name of ['style/views.css', 'style/touch.css', 'style/shell.css', 'chat/chat.css']) {
  for (const [use] of fs.readFileSync(`page/${name}`, 'utf8').matchAll(/[^\n]*var\(--(?:agent|guest|human|lead)\)[^\n]*/g)) assert.fail(`${use} in ${name}`);
}
status.machines.pop();
status.lead = null;

// What a daemon tells by itself: three codes are warnings, and all others are faults.
assert.deepEqual(['machine.disk_full', 'machine.memory_short', 'machine.too_hot', 'net.unreachable'].map((code) => run(`isWarning({ code: '${code}' })`)), [true, true, true, false]);
const told = (...problems) => {
  context.reply = { now: Date.now(), phone: 'phone', unlocked: true, here: false, status, problems };
  run('applyStatus(reply)');
  return plain(run('({ faults: notices.problems.map(({ title }) => title), warnings: notices.warnings.map(({ title }) => title) })'));
};
const LATER = Date.now() + 1000;
const full = { code: 'machine.disk_full', message: 'the disk / on desk is almost full', why: 'w', fix: 'run `murmur machines disk` to see what fills it', at: LATER };
const hot = (heat, at) => ({ code: 'machine.too_hot', message: `the processor of desk is too hot: ${heat} °C (limit 100 °C)`, why: 'w', fix: 'close programs', at });
const short = { code: 'machine.memory_short', message: 'laptop has almost no memory left', why: 'w', fix: 'close programs', at: LATER };
const fault = { code: 'net.gone', message: 'studio stopped answering', why: 'it left the network', fix: 'wake it', at: LATER };
run("notices.problems = []; prefs.seen = {}; globalThis.opened = null; openMachine = (name) => { opened = name; }");
const press = (node, name) => node.find(({ tag, text, attributes }) => tag === 'button' && (text === name || attributes['aria-label'] === name))[0].onclick();
assert.deepEqual(told(full), { faults: [], warnings: ['The disk / on desk is almost full'] });
assert.equal(run('topLine()'), null);
assert.match(run('warningLine()').text, /^The disk \/ on desk is almost fullRun murmur machines disk to see what fills itShow the machineSee the log$/);
press(run('warningLine()'), 'Show the machine');
assert.equal(context.opened, 'desk');
// The same one again is one line with the newest text, and a fault is never among them.
const all = told(full, hot(101, LATER), hot(105, LATER + 5), short, fault);
assert.deepEqual(all.faults, ['Studio stopped answering']);
assert.deepEqual(all.warnings.sort(), ['Laptop has almost no memory left', 'The disk / on desk is almost full', 'The processor of desk is too hot: 105 °C (limit 100 °C)']);
assert.match(run('topLine()').text, /Studio stopped answeringWake it/);
const group = run('warningLine()');
assert.equal(group.text, '3 warnings');
assert.equal(buttons(group)[0].attributes['aria-expanded'], 'false');
buttons(group)[0].onclick();
assert.equal(buttons(run('warningLine()')).filter(({ attributes }) => /Show the machine$/.test(attributes['aria-label'])).length, 3);
// What the machine does not tell any more goes away, and does not come back.
desk.facts.warnings = [{ kind: 'disk_full', about: '/', since: 1 }, { kind: 'too_hot', about: 'Processor', since: 1 }];
laptop.facts.warnings = [{ kind: 'memory_short', about: '', since: 1 }];
assert.equal(told(full, hot(105, LATER + 5), short, fault).warnings.length, 3);
desk.facts.warnings = [{ kind: 'disk_full', about: '/home', since: 1 }];
for (let again = 0; again < 2; again += 1) assert.deepEqual(told(full, hot(105, LATER + 5), short, fault), { faults: ['Studio stopped answering'], warnings: ['Laptop has almost no memory left'] });
// An old one of a machine that is well now is never shown.
assert.equal(told({ ...full, at: LATER - 600000 }, short).warnings.length, 1);
run('dismissProblem()');
assert.equal(run('notices.problems.length'), 0);
run('dismissProblem()');
assert.deepEqual(told(short), { faults: [], warnings: [] });

console.log('the list of chats says where each agent is, and a removed one can only be read');
