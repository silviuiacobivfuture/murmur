// The settings: one tab at a time, a search in all of them, links to their parts, and a
// pop-up and a sound for each type of notification.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  querySelector() { return null; }
  cloneNode() { return this; }
  remove() {}
  scrollIntoView() {}
  focus() { focused = this.attributes.id; }
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join('\n'); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
let focused = null;
const asked = [];
const windowsAsked = [];
const sound = { on: true, chosen: {}, quiet: null, not_in_front: false, paused_until: 0 };
const ROOM = 'a'.repeat(32);
const status = {
  version: '0.8.0', room: 'home', pin_set: false, lead: null, transfers: [], phones: [], questions: [], approvals: [], dialogs: [], changes: [], removed_talks: [], roles: { leading: { state: 'here' }, page: { on: true, machine: 'desk', picked: null, machines: [{ name: 'desk', online: true, able: true, never: false }] } }, humans: [], invitations: [], visits: [], popups: 'simple', tasks: [],
  machines: [{ id: [1], name: 'desk', is_this: true, online: true, facts: null, round_trip_micros: null, queued: 0, agents: [] }],
  rooms: [{ id: ROOM, name: 'home', is_own: true, is_shown: true, has_page: true, machines: 1, online: 1, waiting: 0, agents: [], pin_set: false }],
  login: { has_password: true, machines: [{ name: 'desk', is_this: true, online: true }] },
};
const place = (spot) => ({ spot, monitor: 'pointer', edge: 24 });
const there = {
  result: 'settings', control: 'no', starts: 'no', ssh: 'no', popups: 'simple', fast_sending: false, update_check: true, always_ask: false, rooms: [], phones: [], nets: null, page: null,
  storage: { limits: {}, received: 0, files: { space: 1, automatic: 1 } },
  local: {
    cursor: 'files', terminal: null, at_login: null, keys: { desktop: 'i3', installed: true, loaded: true, keys: [{ action: 'copy', keys: 'Ctrl+Alt+Shift+C' }], problem: null, second: true },
    screen: { settings: { style: 'system', progress: true, boxes: place('top_right'), files: place('bottom_right') } },
  },
};
const sent = [];
const answers = {
  status: () => ({ now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status }), history: () => [], inbox: () => ({ items: [], more: false }),
  'asks/defaults': (body) => {
    if (body.ask === 'windows') windowsAsked.push(body);
    return { reply: 'defaults', password: false, pin: false };
  }, 'asks/route': () => ({ reply: 'router', always_ask: false }),
  'asks/control': (body) => {
    if (body.ask !== 'look') sent.push(body);
    return body.ask === 'look' ? there : { result: 'done', answer: { reply: 'local', text: '' } };
  },
  'asks/backup': () => ({ auto: { on: false }, problem: null, files: [], machines: [] }),
  'asks/sounds': (body) => (body?.ask === 'show' ? { settings: sound, chosen: null, silence: null, plays: { machine: 'desk', why: 'used' }, machines: [{ name: 'desk', is_this: true, online: true, volume: 60 }] } : null),
};
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const context = vm.createContext({
  Node, URL, console, AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout,
  fetch: async (path, options) => {
    const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '').split('?')[0];
    const body = options?.body ? JSON.parse(options.body) : null;
    if (body?.ask === 'set') asked.push([path, body]);
    return { status: 200, ok: true, headers: { get: () => null }, text: async () => JSON.stringify((answers[name] || (() => null))(body)) };
  },
  document: {
    hidden: false, hasFocus: () => false, activeElement: { nodeName: 'BODY' }, addEventListener() {}, querySelector: () => ({}), createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280, innerHeight: 800,
});
context.window = context;
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n');
const run = (code) => vm.runInContext(code, context);
run(listed('src/assets.rs'));
let tree = null;
const byId = (id) => tree && tree.find(({ attributes }) => attributes.id === id)[0];
context.document.getElementById = (name) => byId(name) || (['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
for (const file of ['more', 'own', 'nets', 'sounds', 'sheets', 'settings', 'backup', 'drive']) run(`(() => { ${listed(`src/${file}.rs`)} })()`);
run(`(() => { ${[...fs.readFileSync('src/machines.rs', 'utf8').matchAll(/"\.\.\/(page\/(?:machine|views)\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n')} })()`);
const settled = () => new Promise((ok) => { setTimeout(ok, 20); });
await settled();
context.given = answers.status();
run('applyStatus(given); state.phase = "ready"; state.connection = "online"');
const drawn = async () => {
  tree = run("h('div', null, currentView())");
  await settled();
  tree = run("h('div', null, currentView())");
  run('giveJump(); giveFocus()');
  return tree;
};
const press = async (id, event) => {
  const key = { key: event, preventDefault() {}, stopPropagation() {} };
  if (id.startsWith('tab-')) byId('settings-tabs').onkeydown(key);
  else byId(id).onkeydown(key);
  return drawn();
};
const named = (name) => tree.find(({ attributes }) => attributes['aria-label'] === name)[0];
const titles = () => tree.find(({ attributes }) => /^title-/.test(attributes.id)).map((one) => one.text.trim());
const chosen = () => tree.find(({ attributes }) => attributes.role === 'tab' && attributes['aria-selected'] === 'true').map((one) => one.text.trim());
const type = async (query) => { byId('setting-search').oninput({ target: { value: query } }); return drawn(); };
const foundNames = () => tree.find(({ attributes }) => /^found-/.test(attributes.id)).map(({ attributes }) => attributes['aria-label']);

// Each tab has its parts, in this order, and nothing of the others.
run("openView('Settings')");
await drawn();
const TABS = [
  ['general', 'General', ['First steps', 'This page']], ['notifications', 'Notifications', ['What murmur tells you', 'Pop-ups', 'Look of the boxes', 'Place on the screen', 'Progress of files', 'Sounds', 'When it is quiet']],
  ['access', 'Access', ['Password and machines', 'Nets', 'Web page']], ['agents', 'Agents', ['Text for all agents', 'New agents', 'Messages without an address', 'The log of murmur', 'Defaults for new rooms']],
  ['tasks', 'Tasks', ['Tasks and Plane']], ['advanced', 'This machine', ['Hotkeys', 'Version', 'Faster sending', 'Backup']],
];
assert.deepEqual(tree.find(({ attributes }) => attributes.role === 'tab').map((one) => one.text.trim()), TABS.map(([, title]) => title));
const textOf = {};
for (const [id, title, parts] of TABS) {
  byId(`tab-${id}`).onclick();
  await drawn();
  assert.deepEqual([chosen(), titles()], [[title], parts]);
  assert.equal(tree.find(({ attributes }) => attributes.role === 'tab' && attributes.tabindex === '0').length, 1);
  assert.equal(tree.find(({ attributes }) => attributes.class === 'small soft part-about').length, parts.length);
  textOf[title] = tree.text;
}

// For all machines at once, with what happens on this one.
byId('tab-agents').onclick();
await drawn();
assert.match(tree.text, /On desk, a window opens\. You can watch the agent and type to it\./);
byId('start-windows').onchange({ target: { checked: false } });
await settled();
assert.deepEqual(windowsAsked, [{ ask: 'windows', shown: false, everywhere: true }]);
status.start_windows = { all: false, own: true, no_window: true, no_background: false };
context.given = answers.status();
run('applyStatus(given)');
assert.match((await drawn()).text, /desk has a choice of its own[^]*No window can open on desk now/);

// The arrows go round, and the keyboard stays on the tabs. The tab is kept.
byId('tab-advanced').onclick();
await press('tab-advanced', 'ArrowDown');
assert.deepEqual([chosen(), focused], [['General'], 'tab-general']);
await press('tab-general', 'ArrowLeft');
assert.deepEqual(chosen(), ['This machine']);
await press('tab-advanced', 'Home');
await press('tab-general', 'ArrowRight');
assert.deepEqual([chosen(), focused], [['Notifications'], 'tab-notifications']);
run("openView('Home')");
await drawn();
run("openView('Settings')");
await drawn();
assert.deepEqual(chosen(), ['Notifications']);

// Old links lead to the right tab, and the keyboard goes on from there.
for (const [part, tab] of Object.entries({ guide: 'General', version: 'This machine', sending: 'This machine', hotkeys: 'This machine', boxes: 'Notifications', place: 'Notifications', progress: 'Notifications', news: 'Notifications', sounds: 'Notifications', quiet: 'Notifications', page: 'General', password: 'Access', popups: 'Notifications', web: 'Access', texts: 'Agents', starts: 'Agents', plane: 'Tasks', router: 'Agents', defaults: 'Agents' })) {
  run(`openSettings('${part}')`);
  await drawn();
  assert.deepEqual([chosen(), focused], [[tab], `title-${part}`], part);
}
run("openView('Home'); openPassword()");
await drawn();
assert.deepEqual([chosen(), focused], [['Access'], 'title-password']);

// The search finds by title and by words, and Enter opens the first.
await type('hot');
// What begins so comes first.
assert.deepEqual([foundNames()[0], foundNames().includes('A machine is too hot, in Notifications')], ['Hotkeys, in This machine', true]);
assert.deepEqual(chosen(), []);
await type('dark');
assert.deepEqual(foundNames(), ['Theme, in General']);
// Returning false would keep Enter from the button.
assert.equal(byId('scroll-settings').onkeydown({ key: 'Enter' }), undefined);
await press('setting-search', 'ArrowDown');
assert.equal(focused, 'found-0');
await press('setting-search', 'Enter');
assert.deepEqual([chosen(), titles().length, byId('setting-search').value], [['General'], 2, '']);
await type('your machines');
assert.equal(foundNames()[0], 'Your machines, in Access');
await type('no such thing');
assert.ok(tree.text.includes('No setting has these words') && !foundNames().length);
await press('setting-search', 'Escape');
assert.deepEqual([chosen(), focused, byId('setting-search').value], [['General'], 'setting-search', '']);
// What it finds is there, by the same title.
await type('e');
const everything = new Set(foundNames());
await type('a');
for (const name of foundNames()) everything.add(name);
assert.ok(everything.size > 45, `${everything.size} settings`);
const missing = [];
for (const name of everything) {
  const [, title, tab] = /^(.+), in (General|Notifications|Access|Agents|Tasks|This machine)/.exec(name);
  if (!textOf[tab].toLowerCase().includes(title.toLowerCase()) && !['Set up your room', 'Plane', 'Default PIN'].includes(title)) missing.push(name);
}
assert.deepEqual(missing, []);

// The place on the screen: a picture with nine fields, one stop for Tab, and the arrows.
const change2 = () => JSON.parse(JSON.stringify(sent.pop().change));
run("openSettings('place')");
await drawn();
assert.equal(tree.find(({ attributes }) => /^spot /.test(attributes.class || '')).length, 18);
byId('Notification boxes-bottom_left').onclick();
await settled();
assert.deepEqual(change2(), { request: 'local', ask: 'screen', change: { set: 'place', part: 'boxes', place: place('bottom_left') } });
const pictures = tree.find(({ attributes }) => attributes.class === 'screen-picture');
const arrow = (key) => pictures[1].onkeydown({ key, preventDefault() {} });
arrow('ArrowRight');
arrow('ArrowDown');
assert.equal(sent.length, 0);
arrow('ArrowUp');
await settled();
assert.deepEqual(change2().change, { set: 'place', part: 'progress', place: place('right') });
byId('Progress of files-bottom_right').onclick();
assert.equal(sent.length, 0);
byId('try-screen').onclick();
await settled();
assert.equal(change2().ask, 'try_screen');
run("openSettings('boxes')");
await drawn();
byId('Who shows the boxes-murmur').onclick();
await settled();
assert.deepEqual(change2().change, { set: 'style', style: 'murmur' });
run("openSettings('hotkeys')");
await drawn();
assert.ok(tree.text.includes('Both sets of keys work. The second set is for a Moonlight stream.'));
byId('set-keys-change').onclick();
await drawn();
const hotkeySheet = () => run("h('div', null, state.overlay.view(state.overlay))");
assert.match(hotkeySheet().text, /Hotkeys on desk[^]*An empty field keeps its key/);
run("state.overlay.values = ['F7', '', 'F8', '']; state.overlay.view(state.overlay); state.overlay.submit()");
await settled();
assert.deepEqual(change2(), { request: 'local', ask: 'install_keys', copy: 'F7', add: null, paste: 'F8', window: null });
run('state.overlay = null');

// Each type has what it can do, in the order of murmur-proto.
run("openSettings('news')");
await drawn();
const NEWS = run('soundScript.made.NEWS');
const ids = NEWS.map(([id]) => id);
assert.equal(ids.join(), 'message,question,permission,change,task,sign_in,limit,person,shared_message,shared_question,shared_permission,access,stopped,stuck,leaderless,not_sent,problem,answer,offline,disk_full,too_hot,memory_short,page_moved,turn_ended,task_done,received,sent,paste,version');
const only = (what) => NEWS.filter(([, , , , has]) => has === what).map(([id]) => id).join();
assert.equal(only('sound'), 'task,stopped,stuck,offline,turn_ended,task_done,version');
assert.equal(only('popup'), 'page_moved,sent,paste');
for (const [id, , title, about, has] of NEWS) {
  assert.ok(tree.text.includes(title) && tree.text.includes(about), id);
  assert.deepEqual([Boolean(byId(`popup-${id}`)), Boolean(byId(`sound-${id}`))], [has !== 'sound', has !== 'popup'], id);
}
const change = async (act) => {
  act();
  await settled();
  const [path, body] = asked.pop();
  assert.ok(path.endsWith('/asks/sounds'), path);
  return body.change;
};
const done = () => run('notices.done.text');
const choose = (id, value) => { byId(id).onclick(); context.value = value; run('state.menu.choose(value); state.menu = null'); };
assert.deepEqual(await change(() => byId('popup-too_hot').onchange({ target: { checked: false } })), { set: 'popup', news: 'too_hot', on: false });
assert.ok(done().includes('A machine is too hot: pop-up off'), done());
assert.deepEqual(await change(() => choose('sound-too_hot', null)), { set: 'type', news: 'too_hot', sound: null });
assert.ok(done().includes('A machine is too hot: No sound'), done());
assert.deepEqual(await change(() => choose('sound-turn_ended', 'done')), { set: 'type', news: 'turn_ended', sound: 'done' });
assert.deepEqual(await change(() => named('A machine is away or needs care: all pop-ups off').onclick()), { set: 'popups', kind: 'machines', on: false });
const groups = () => tree.find(({ attributes }) => attributes.class === 'line news-head').map(({ kids }) => [kids[0].text.trim(), kids.length]);
assert.deepEqual(groups(), [['An agent needs you', 3], ['Another person needs you', 3], ['Something went wrong', 3], ['A machine is away or needs care', 3], ['Work is done', 1], ['New files and versions', 3]]);
assert.equal(named('An agent needs you: all pop-ups on').attributes['data-tip'], 'All its pop-ups are on');

// What is set for one type goes before its group. What a later version adds does no harm.
Object.assign(sound, { chosen: { machines: 'call', files: 'soft' }, types: { too_hot: null, disk_full: 'bell', storm: 'soft' }, hidden: ['sent', 'paste', 'received', 'storm'], on: false });
status.popups = 'off';
context.given = answers.status();
run('applyStatus(given); soundScript.made.loadSounds()');
await settled();
await drawn();
const wordOf = (id) => byId(`sound-${id}`).attributes['aria-label'].split(': ').at(-1);
assert.deepEqual(['offline', 'too_hot', 'disk_full', 'received', 'message'].map(wordOf), ['Call', 'No sound', 'bell', 'Soft', 'Call']);
assert.deepEqual(['sent', 'message'].map((id) => byId(`popup-${id}`).attributes.checked), [undefined, '']);
assert.equal(named('New files and versions: all pop-ups off').attributes['data-tip'], 'All its pop-ups are off');
assert.ok(tree.text.includes('Pop-ups are off on desk') && tree.text.includes('Sounds are off on all your machines'));
assert.equal(byId('popup-message').attributes.disabled, undefined);
console.log(`${TABS.length} tabs, ${everything.size} settings that the search finds and ${NEWS.length} types are right`);
process.exit(0);
