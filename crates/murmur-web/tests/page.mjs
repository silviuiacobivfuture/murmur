// Loads the page's scripts as the server joins them, and checks whom the page
// offers to write to. Only what these views need of a browser is imitated.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) {
    Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } });
  }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) {
    assert.ok(!name.startsWith('on'), `browsers block ${name} as an attribute`);
    this.attributes[name] = value;
  }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  // A command in a sentence is part of it.
  get words() { return this.data ?? this.kids.map((kid) => kid.words).join(''); }
  get text() { return this.data ?? (this.attributes.class === 'note' ? this.words : [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join(' ')); }
}

const context = vm.createContext({
  Node, URL, console, setInterval() {}, setTimeout, clearTimeout, draw() {},
  document: {
    createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), addEventListener() {},
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener() {},
  navigator: { platform: 'Linux', userAgent: '' },
  location: { hash: '', href: 'https://desk.example/' },
  innerWidth: 1280,
});
context.window = context;

const listed = [...fs.readFileSync('src/assets.rs', 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
// The last one starts the page, which needs a whole browser.
assert.equal(listed.pop(), 'page/start.js');
vm.runInContext(listed.map((path) => fs.readFileSync(path, 'utf8')).join('\n'), context);
const run = (code) => vm.runInContext(code, context);
// The screens that are loaded later, as the module they are.
for (const file of ['more', 'inside', 'machines', 'chat', 'agents']) run(`(() => { ${[...fs.readFileSync(`src/${file}.rs`, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n')} })()`);
// The files share one scope, where the later of two with one name would win.
const functions = listed.flatMap((path) => [...fs.readFileSync(path, 'utf8').matchAll(/^(?:async )?function (\w+)/gm)].map(([, name]) => name));
assert.deepEqual(functions.filter((name, index) => functions.indexOf(name) !== index), []);
const textOf = (code) => run(`h('div', null, ${code})`).text;

// The colours are the same as the window's.
const css = fs.readFileSync('page/style/theme.css', 'utf8');
const rust = fs.readFileSync('../murmur-window/src/theme.rs', 'utf8');
const renamed = { selected: 'chosen', line: 'edge' };
for (const [theme, from] of [['DARK', ':root {'], ['LIGHT', ':root[data-theme="light"] {']]) {
  const block = css.slice(css.indexOf(from)).split('}')[0];
  const own = Object.fromEntries([...block.matchAll(/--([a-z-]+): (#[0-9a-f]{6});/g)].map(([, name, colour]) => [name, colour]));
  const palette = rust.slice(rust.indexOf(`const ${theme}: Palette`)).split('};')[0];
  const theirs = [...palette.matchAll(/([a-z_]+): rgb\(0x([0-9a-f]{6})\)/g)]
    .map(([, name, colour]) => [renamed[name] || name.replace('_', '-'), `#${colour}`]);
  assert.deepEqual(own, Object.fromEntries(theirs), theme);
}

// Icons have four sizes, and larger ones only where nothing else is shown.
for (const path of listed) {
  for (const [use, pixels] of fs.readFileSync(path, 'utf8').matchAll(/\bicon\([^()]*?, (\d+)[,)]/g)) {
    assert.ok([14, 16, 18, 20, 24, 36].includes(Number(pixels)), `${use} in ${path}`);
  }
}

// How wide a view is follows the padding around it.
assert.equal(run('viewWidth()'), 1280 - 224 - 64);
context.innerWidth = 390;
assert.equal(run('viewWidth()'), 390 - 32);
context.innerWidth = 1920;
assert.equal(run('viewWidth()'), 1360);
context.innerWidth = 1280;

// The server still has fields named as before 0.4.0. Nothing else is translated.
const read = (value) => JSON.parse(run(`JSON.stringify(JSON.parse(${JSON.stringify(JSON.stringify(value))}, inNewWords))`));
assert.deepEqual(read({
  session: 'office', sessions: [{ id: 'a' }], orchestrator: { agent: 'docs' }, problems: [{ code: 'room.none' }], other: { session_name: 'b', claude_session: 'c', text: 'session.none' },
}), {
  room: 'office', rooms: [{ id: 'a' }], lead: { agent: 'docs' }, problems: [{ code: 'room.none' }], other: { room_name: 'b', claude_session: 'c', text: 'session.none' },
});

// Nothing is left of what rooms do instead: neither on the page nor in its texts.
const left = [
  /^page\/net\.js: const NEW_NAMES/, /\bteam\b(?=[:,?}\s)]| \|)/, /sessionStorage/, /[Cc]laude[ _]session/, /A team that \$\{agent\} was in until 0\.4/,
];
const files = fs.readdirSync('page', { recursive: true }).filter((name) => /\.(js|css|html)$/.test(name)).map((name) => `page/${name}`);
assert.ok(files.length > 60, `${files.length}`);
for (const path of files) {
  for (const text of fs.readFileSync(path, 'utf8').split('\n')) {
    assert.ok(!/teams|orchestrator|@team/i.test(text) || left[0].test(`${path}: ${text}`) || /const isReserved = /.test(text), `${path}: ${text}`);
    // The group that a message went to is called so on the wire.
    assert.ok(!/['"`>][^'"`<]*\bteam\b[^'"`<]*['"`<]/i.test(text) || left.slice(1).some((known) => known.test(text)), `${path}: ${text}`);
  }
}

// `works` gives agents their project.
const show = (machines, works = {}) => {
  const agents = machines.filter((one) => !one.is_foreign).flatMap((one) => one.agents.map(({ name }) => ({ agent: { agent: name, machine: one.name }, roles: [], project: works[`${name}@${one.name}`] || null, counts: true })));
  const projects = [...new Set(Object.values(works))].map((key) => ({ id: key, key, name: key, open: 0 }));
  context.given = { machines, approvals: [], questions: [], dialogs: [], humans: [], phones: [], invitations: [], lead: null, settings: { agents, projects, lacks: [] } };
  run("Object.assign(state, { connection: 'online', status: given })");
};
const machine = (name, agents = []) => ({
  id: [...name].map((letter) => letter.charCodeAt(0)), name, online: true, is_this: name === 'desk',
  agents: agents.map((agent) => ({ name: agent, title: '', status: 'idle', activity: '', policy: { policy: 'ask', source: 'default' } })),
});
const offered = (purpose, query) => {
  context.query = query;
  return JSON.parse(run(`JSON.stringify(find({ ...finder('${purpose}'), query }))`)).filter(({ router }) => !router).map(({ to }) => to);
};
// The button is first. What can be typed stands behind another one.
const explains = (view) => {
  const closed = textOf(view);
  assert.ok(closed.includes('New agent') && closed.includes('Add a Claude that is open') && !closed.includes('Type /murmur'), closed);
  run("openWays.add('').add('studio')");
  const text = textOf(view);
  run('openWays.clear()');
  for (const part of ['1. Open a terminal there and run claude.', '2. Type /murmur in it.', 'It then appears here.',
    'run murmur plugin install on that machine. Then start claude again', 'Copy /murmur']) assert.ok(text.includes(part), `${part} in ${text}`);
};

// Without agents, both lists say how one joins.
show([machine('desk'), machine('studio')]);
for (const view of ["finderView(finder('write'))", 'conversationList()']) {
  const text = textOf(view);
  assert.ok(text.includes('No agent has joined yet'), text);
  explains(view);
}
// One that is off says so, and another one is offered.
run('state.status.machines[1].online = false');
assert.ok(textOf('beginAgent(machines()[1])').includes('studio is offline. Turn it on.'));
assert.ok(textOf('beginAgent(machines()[1])').includes('Start one on desk'));
run('state.status.machines[1].online = true');

// The name of a machine is never taken for a project.
for (const typed of ['@studio', 'studio', 'STU']) {
  assert.deepEqual(offered('write', typed), []);
  const view = 'finderView({ ...finder("write"), query })';
  const text = textOf(view);
  assert.ok(text.includes('No agent has joined on studio'), text);
  explains(view);
}

// It is named too when other machines have agents.
show([machine('desk', ['docs']), machine('studio')], { 'docs@desk': 'SHOP' });
run("talk.filter = '@studio'");
assert.ok(textOf('conversationList()').includes('No agent has joined on studio'));
run("talk.filter = ''");

// An unknown group is not offered, but an agent can be written to by address.
assert.deepEqual(offered('write', '@nobody'), []);
assert.ok(textOf('finderView({ ...finder("write"), query })').includes('No agent or group has this name.'));
assert.deepEqual(offered('write', 'later@studio'), ['later@studio']);

// A group is all agents of the room, or those of a project.
assert.deepEqual(offered('write', '@shop'), ['@shop']);
assert.deepEqual(offered('write', '@all'), ['@all']);
const whyNot = (to) => run(`whyNotSend('${to}', { ...draftFor('${to}'), text: 'Hello' })`);
assert.match(whyNot('@gone'), /^No agent/);
assert.equal(whyNot('@shop'), null);
assert.equal(whyNot('@all'), null);
assert.equal(whyNot('docs@desk'), null);
run('log.loaded = true; log.complete = true');

// An interrupted paste says what it is about, and can only continue if the rest is there.
const paste = (state) => {
  context.paste = { from: 'studio', names: ['photos/', 'a.pdf'], done: 25, total: 100, started: 0, state, is_old: true };
  return run('state.status.paste = paste; pasteCard()').text;
};
assert.ok(paste('ready').includes('The paste from studio was interrupted'));
assert.ok(paste('ready').includes('photos/, a.pdf'));
assert.ok(paste('ready').includes('the clipboard of desk. You copied something else since.'));
assert.ok(paste('waiting').includes('studio is not online'));
assert.ok(!paste('running').includes('Continue'));

// A machine says its policy, also when each of its agents has its own.
context.own = { ...machine('desk', ['docs']), facts: { policy: { policy: 'auto', source: 'machine' } } };
run("own.agents[0].policy = { policy: 'ask', source: 'agent' }");
assert.equal(run('machinePolicy(own)'), 'auto');
run("own.facts.policy = { policy: 'ask', source: 'default' }");
assert.equal(run('machinePolicy(own)'), null);

// The page opens again where it was left. A new tab starts at Home, with the same
// room and a way to go on.
const storage = () => {
  const kept = new Map();
  return {
    kept, getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value), removeItem: (key) => kept.delete(key),
  };
};
Object.assign(context, { sessionStorage: storage(), localStorage: storage(), home: 'a'.repeat(32), office: 'b'.repeat(32) });
run(`Object.assign(state, { view: 'Messages', status: { machines: [], rooms: [{ id: home, is_shown: true }, { id: office }] } });
  here.id = home; talk.selected = 'docs@desk';
  here.elsewhere = new Map([[office, { ...newTalk(), selected: 'mail@lap' }], ['c'.repeat(32), { ...newTalk(), selected: 'old@gone' }]]);
  rememberPlace();`);
const startAgain = () => run("here.id = null; here.elsewhere = new Map(); Object.assign(talk, newTalk()); state.view = 'Home'; recallPlace();");
startAgain();
assert.equal(run('state.view'), 'Messages');
context.sessionStorage = storage();
startAgain();
assert.deepEqual([run('state.view'), run('here.id'), run('talk.selected')], ['Home', context.home, 'docs@desk']);
assert.equal(run('here.recent[0].who'), 'docs@desk');
assert.equal(run('here.elsewhere.size'), 1);
assert.equal(run('here.elsewhere.get(office).selected'), 'mail@lap');
run('forgetPlace()');
assert.equal(context.localStorage.kept.size, 0);
context.localStorage.setItem('murmur-place', '{"view":"constructor","room":"../x","talks":{"y":1}}');
startAgain();
assert.deepEqual([run('state.view'), run('here.id'), run('here.elsewhere.size')], ['Home', null, 0]);

// Agents of another Human: whose they are, and how they get here.
const foreign = { ...machine('annpc', ['design']), is_foreign: true, human: 'ann' };
show([machine('desk', ['docs']), foreign]);
run("state.status.room = 'office'; state.status.rooms = [{ id: home, is_shown: true, is_own: true }, { id: office }]");
assert.ok(textOf('roomScript.made.roomPage()').includes('Of others'));
assert.ok(textOf("roomScript.made.aboutView('design@annpc')").includes('Only ann decides about it.'));
foreign.agents = [];
assert.ok(textOf('beginAgent(machines()[1])').includes('Only ann starts agents there.'));
assert.ok(textOf('beginAgent(machines()[1])').includes('Ask ann for an agent'));

// A message to a closed Claude says that it waits, and never that it wakes it.
show([machine('desk', ['docs', 'web']), { ...machine('studio', ['mail']), online: false }]);
run("state.status.machines[0].agents[0].status = 'offline'");
const got = (state, to) => run(`look('delivery', deliveryOf({ state: '${state}', to: '${to}' })).word`);
assert.equal(got('ready', 'docs@desk'), 'Waits until Claude is opened');
assert.equal(got('received', 'docs@desk'), 'Waits until Claude is opened');
assert.equal(got('delivered', 'docs@desk'), 'Delivered');
assert.equal(got('ready', 'web@desk'), 'Waking agent');
assert.equal(got('ready', 'mail@studio'), 'Waits for its machine');
assert.equal(run("sentText('docs@desk', [{ state: 'ready', to: { agent: 'docs', machine: 'desk' } }])"), 'To docs@desk: waits until claude is opened');

// Who does not exist any more is behind one line at the end, and is not offered.
const say = (sequence, agent, on, team = null) => ({
  key: `m-${sequence}`, id: { author: on.id, sequence }, machine: on.name, timestamp: { millis: sequence, counter: 0 }, state: 'delivered',
  event: { message: { from: 'user', to: { agent, machine: on.name }, machine: on.id, team, text: `To ${agent}`, attachments: [], reply_to: null, hops: 0 } },
});
const [desk, studio, away] = [machine('desk', ['docs']), machine('studio'), { ...machine('laptop'), online: false }];
show([desk, away]);
context.told = [say(1, 'docs', desk), say(2, 'old', desk), say(3, 'build', studio), say(4, 'later', away)];
run("state.status.room = 'home'; Object.assign(log, { sorted: told }); sortThreads(true); Object.assign(talk, newTalk())");
const rows = () => textOf('conversationLines().map((who) => conversationRow(who))');
const lines = () => JSON.parse(run('JSON.stringify(conversationLines())'));
assert.deepEqual(lines(), ['#several', '@all', '#agents', 'later@laptop', 'docs@desk', 2]);
assert.ok(rows().includes('Removed agents (2)'));
assert.ok(!rows().includes('To old'));
run('talk.withRemoved = true');
assert.deepEqual(lines(), ['#several', '@all', '#agents', 'later@laptop', 'docs@desk', 2, 'build@studio', 'old@desk']);
// They have one line, and look like a part of the line above them.
assert.ok(!rows().includes('To old'));
assert.match(rows(), /old@desk, removed.*old.*desk/);
assert.ok(!/Close the list/.test(rows()));
assert.deepEqual(JSON.parse(run('JSON.stringify(conversationLines().map(heightOfTalk))')), [36, 80, 36, 80, 80, 48, 48, 48]);
assert.equal(whyNot('old@desk'), 'old was removed from this room. You can read the chat, but you cannot write to it.');
assert.deepEqual(offered('write', 'old@desk'), []);
run("talk.withRemoved = false; talk.filter = 'build'");
assert.deepEqual(lines(), [1]);
assert.ok(!textOf('conversationList()').includes('No agent or group has this name'));
// It joined again.
desk.agents.push(machine('desk', ['old']).agents[0]);
run("talk.filter = ''");
assert.deepEqual(lines(), ['#several', '@all', '#agents', 'later@laptop', 'old@desk', 'docs@desk', 1]);
