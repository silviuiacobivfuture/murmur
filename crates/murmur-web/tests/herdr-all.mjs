// The layout herdr can do all that the page does. Nothing here is a list made by hand: the
// views, the actions and the keys are those that the page has. So whoever adds one, and
// makes it impossible in herdr, sees it here.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const elements = new Map();
class Node {
  constructor(data, tag) {
    Object.assign(this, { data, tag, kids: [], attributes: {}, dataset: {}, isConnected: true, style: { setProperty(name, to) { this[name] = to; } } });
  }
  append(...kids) { this.kids.push(...kids); }
  replaceChildren(...kids) { this.kids = kids; }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  hasAttribute(name) { return name in this.attributes; }
  addEventListener() {}
  closest() { return null; }
  cloneNode() { return this; }
  focus() {}
  querySelectorAll() { return []; }
  get id() { return this.attributes.id; }
  get nodeName() { return (this.tag || '').toUpperCase(); }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(' '); }
  all(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.all(matches))]; }
}
const kept = new Map();
const store = { getItem: (key) => kept.get(key) ?? null, setItem: (key, to) => kept.set(key, to), removeItem: (key) => kept.delete(key) };
const body = new Node(undefined, 'body');
const context = vm.createContext({
  Node, URL, console, setInterval() {}, setTimeout() {}, clearTimeout() {}, AbortController, AbortSignal, requestAnimationFrame() {},
  localStorage: store, sessionStorage: store, getSelection: () => '',
  document: {
    hidden: false, activeElement: body, body, head: new Node(undefined, 'head'), documentElement: new Node(undefined, 'html'), styleSheets: [],
    createElement: (tag) => new Node(undefined, tag), createElementNS: (_, tag) => new Node(undefined, tag), createTextNode: (data) => new Node(data),
    getElementById: (id) => (id.startsWith('herdr') ? null : elements.get(id) || (/^(feed|prompt|asked|hd)-/.test(id) ? null : elements.set(id, new Node(undefined, 'div')).get(id))),
    addEventListener() {}, querySelector: () => new Node(), querySelectorAll: () => [],
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {},
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', href: 'https://desk.example/herdr', pathname: '/herdr' },
  history: { state: null, pushState(_, __, to) { context.location.pathname = to || context.location.pathname; }, replaceState(_, __, to) { context.location.pathname = to; }, back() {} },
  innerWidth: 1280, innerHeight: 800,
});
context.window = context;
const run = (code) => vm.runInContext(code, context);
const listed = (path) => [...fs.readFileSync(path, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, file]) => file);
const source = (files) => files.map((path) => fs.readFileSync(path, 'utf8')).join('\n');
const start = fs.readFileSync('page/start.js', 'utf8');
const [from, to] = ['// The open view with what belongs', '// The back button or gesture'].map((mark) => start.indexOf(mark));
assert.ok(from > 0 && to > from, 'the views are still drawn by start.js');
run(`${source([...listed('src/assets.rs').filter((path) => path !== 'page/start.js'), ...listed('src/work.rs')])}
  let guarded = false; const trail = []; const guardBack = () => {}; function draw() {}
  ${start.slice(from, to)}
  startLayout();`);

const room = (id, name, shown) => ({ id, name, is_shown: shown, is_own: true, waiting: 0, machines: 1, online: 1 });
const HOME = '0'.repeat(32);
const agent = (name) => ({ name, title: '', status: 'idle', folder: '~/code', activity: '', since: 0, policy: { policy: 'ask', source: 'default' } });
context.given = {
  room: 'home', rooms: [room(HOME, 'home', true), room('f'.repeat(32), 'office', false)], pin_set: false, approvals: [], questions: [], dialogs: [], transfers: [], role_requests: [], phones: [],
  machines: [{ id: [1], name: 'desk', online: true, is_this: true, facts: null, agents: [agent('api'), agent('web')] }],
};
run(`show = () => {}; call = async () => ({}); act = () => {}; loadFor = () => {};
  Object.assign(state, { phase: 'ready', connection: 'online', status: given }); here.id = '${HOME}';`);
run(source(listed('src/herdr.rs')));

const drawn = () => {
  run('drawHerdr()');
  return run('herdrView()');
};
const openViews = () => drawn().all((node) => node.attributes.id === 'hd-view').map((node) => node.text.trim());
const key = (name, more = {}) => {
  context.event = { key: name, ctrlKey: false, altKey: false, metaKey: false, shiftKey: false, target: new Node(), preventDefault() {}, ...more };
  return run('onKey(event)');
};
const after = (name) => {
  key('b', { ctrlKey: true });
  key(name);
};
const inHerdr = (what) => assert.ok(run('layout.isOpen') && context.location.pathname === '/herdr', `${what} left the layout herdr`);

// Every view of the page opens in a pane, and what the page draws for it is what is there.
const views = run('Object.keys(VIEWS_DRAWN)');
const named = run('[...VIEWS.map(([view]) => view), ...PARTS.keys(), ...[...SHARED.values()].flat()]');
for (const view of named) assert.ok(views.includes(view), `${view} is drawn by nothing`);
run("for (const view of Object.keys(VIEWS_DRAWN)) VIEWS_DRAWN[view] = () => h('p', null, `this is ${view}`);");
run("Object.assign(work, { machine: '01', agent: 'api', turn: here.turn })");
for (const view of views) {
  run(`openView('${view}')`);
  assert.deepEqual(openViews(), [`this is ${view}`]);
  inHerdr(view);
}

// Each view that has a name can be found with the mouse: in the menu and in an empty pane,
// and those of the navigation in the sidebar.
const titles = run('placesToGo().map(([view]) => nameOfView(view))');
const menu = run('viewMenu().items.map(([name]) => name)');
after('c');
const empty = drawn();
const [choices] = empty.all((node) => (node.attributes.class || '').includes('hd-choose'));
const [side] = empty.all((node) => (node.attributes.class || '').includes('hd-views'));
for (const title of titles) {
  assert.ok(menu.some((name) => name.startsWith(title)), `${title} in the menu`);
  assert.ok(choices.text.includes(title), `${title} in an empty pane`);
}
for (const title of run('VIEWS.map(([view]) => nameOfView(view))')) assert.ok(side.text.includes(title), `${title} in the sidebar`);

// The finder is the one of the page. It offers every action, and each runs here.
run('for (const action of ACTIONS) Object.assign(action, { when: null, run: () => { ran.push(action.name); } }); var ran = [];');
run("state.overlay = finder('go')");
const offered = run("find(finder('go'))");
const actions = run('ACTIONS.map(({ name }) => name)');
for (const name of actions) {
  const one = offered.find(({ action }) => action && action.name === name);
  assert.ok(one, `${name} is not in the finder`);
  context.one = one;
  run("choose(finder('go'), one)");
  inHerdr(name);
}
assert.deepEqual([...run('ran')], [...actions]);
for (const view of run('VIEWS.map(([view]) => view)')) assert.ok(offered.some((one) => one.view === view), view);

// Every key of the page counts in a view. Two are the same everywhere: one finds anything,
// and the other lists the keys.
run("var pressed = []; pageKey = (event) => { pressed.push(nameOfPress(event)); return true; }; openView('Tasks')");
drawn();
const names = run('KEYS.filter(([, , , , does]) => does).flatMap(([, keys]) => keys.split(" "))');
for (const name of names.filter((one) => !['ctrl+k', 'f1'].includes(one))) {
  const [last, ...held] = name.split('+').reverse();
  const sent = last.replace(/^arrow(.)/, (_, letter) => `Arrow${letter.toUpperCase()}`);
  run('pressed.length = 0');
  key(last === 'escape' ? 'Escape' : sent, { altKey: held.includes('alt'), ctrlKey: held.includes('ctrl') });
  assert.deepEqual([...run('pressed')], [name]);
}
// Beside an agent a letter does nothing, since it could answer what is asked.
run("openAgent('api@desk'); pressed.length = 0");
drawn();
for (const name of ['a', 'd', 'j', 'x']) key(name);
assert.deepEqual([...run('pressed')], []);
key('n', { altKey: true, code: 'KeyN' });
assert.deepEqual([...run('pressed')], ['alt+n']);

// Two views in one tab: one is open, the other waits and keeps its place.
run("ui.spaces.clear(); live.pane = null; openView('Tasks')");
drawn();
run('openView("Task"); tasksHere().key = "API-1"');
drawn();
after('v');
run("openTab('Machines')");
assert.deepEqual(openViews(), ['this is Machines']);
run('openView("Machine"); state.machine = "01"');
assert.deepEqual(openViews(), ['this is Machine']);
after('h');
assert.deepEqual(openViews(), ['this is Task']);
assert.equal(run('board.key'), 'API-1');
assert.match(drawn().text, /Machine[^]*One view is open at a time/);
// Back leads to the view that was there before, in this pane only.
run('layout.mode.goBack()');
assert.deepEqual(openViews(), ['this is Tasks']);
after('l');
assert.deepEqual(openViews(), ['this is Machine']);

// After loading again each pane has its view, or the list that it belonged to.
drawn();
run('live.pane = null; recallSpaces()');
assert.deepEqual(openViews(), ['this is Machines']);
after('h');
assert.deepEqual(openViews(), ['this is Tasks']);
for (const broken of ['{"view":4}', '{"view":"Nothing"}', '7', 'null', '{"view":"Work","work":{"machine":1}}']) {
  context.broken = JSON.parse(broken);
  const place = run('checkedPlace(broken)');
  assert.ok(place === null || views.includes(place.view), broken);
}

// Cards are in one place only. With the Inbox open they are there.
context.item = {
  id: { author: [1], sequence: 7 }, machine: 'desk', timestamp: { millis: Date.now() },
  event: { dialog: { from: 'api', ask: { permission: { tool: 'Bash', detail: 'rm -r build', is_cut: false } } } },
};
run("ui.spaces.clear(); live.pane = null; state.status = { ...given, dialogs: [item] }; inbox.items = null; openAgent('api@desk')");
const cards = () => drawn().all((node) => (node.attributes.class || '').includes('hd-asked')).length;
assert.equal(cards(), 1);
after('v');
run("openTab('Home')");
assert.equal(cards(), 0);
assert.match(drawn().text, /Answer it in the Inbox/);
run('state.status = given');

// A view has the width of its pane, and the styles for a narrow window count there.
run('ui.spaces.clear(); live.pane = null');
drawn();
after('v');
run("openTab('Rooms')");
drawn();
assert.equal(run('pageWidth()'), 640);
assert.ok(run('isNarrow()') && !run('isPhone()') && !run('isSmall()'));
const rule = (text, inside) => ({ media: { mediaText: text }, cssRules: inside.map((cssText) => ({ cssText })) });
const sheet = { cssRules: [{}, rule('(max-width: 599.98px)', ['.a { top: 0px; }']), rule('(hover: hover)', ['.b { top: 0px; }'])], insertRule(text, at) { this.cssRules.splice(at, 0, { text }); } };
context.document.styleSheets.push(sheet);
drawn();
drawn();
assert.deepEqual(sheet.cssRules.map(({ text }) => text).filter(Boolean), ['@container hd-view (max-width: 599.98px) { .a { top: 0px; } }']);
assert.ok(sheet.cssRules[2].text);

// On a phone one pane fills the screen, and the views are in the list behind "switch".
context.innerWidth = 390;
assert.deepEqual(openViews(), ['this is Rooms']);
run('toggleSidebar()');
assert.match(drawn().text, /switch[^]*agents[^]*views[^]*Machines/);
context.innerWidth = 1280;

// One clear way out, and the view of the page is the one that it had.
after('q');
assert.deepEqual([context.location.pathname, run('layout.isOpen'), run('layout.width'), run('live.pane')], ['/', false, null, null]);

// Nothing else of the page asks which layout is open. Whoever adds such a place has to
// decide what it does in herdr, and then counts it here.
// In herdr the chat is not beside the command, so the command says where its answer comes.
const ASKS = { 'page/drive/commands.js': 1, 'page/layout.js': 10, 'page/topline.js': 2, 'page/start.js': 1, 'page/shell.js': 1, 'page/keys.js': 1, 'page/views/composer.js': 3, 'page/overlays/finder.js': 3 };
const all = fs.readdirSync('page', { recursive: true }).map((path) => `page/${path.replaceAll('\\', '/')}`).filter((path) => path.endsWith('.js') && !path.startsWith('page/herdr/'));
for (const path of all) {
  const found = [...fs.readFileSync(path, 'utf8').matchAll(/layout\.isOpen|setLayout\(/g)].length;
  assert.equal(found, ASKS[path] || 0, `${path} asks for the layout`);
}
// What follows the drawing of a view is for both: dialogs, menus, the focus, the results.
assert.ok(!/drawLayout\(inside\)\) return/.test(start));
process.exit(0);
