// What fills the disk of a machine: its script comes once the tab is opened, asks for the last
// scan, and shows the parts of it level by level.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener() {}
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join('\n'); }
}
const asked = [];
const GB = 1e9;
const part = (name, size, more) => ({ name, size: size * GB, files: 3, ...more });
const scan = { running: null, places: ['/'], found: { place: '/', at: 1, took_ms: 5, measure: 'on_disk', used: 90 * GB, unreadable: 0, unreadable_places: [], groups: [], part: part('/', 80, { parts: [part('logs', 20), part('home', 60, { more: true })] }) } };
const live = { disks: [{ place: '/', total: 100 * GB, available: 10 * GB }] };
function answer(path, body) {
  asked.push(body);
  return [200, { disk: scan }];
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const context = vm.createContext({
  Node, URL, console, AbortSignal: {}, setInterval() {}, setTimeout() {}, clearTimeout() {},
  fetch: async (path, { body } = {}) => {
    const [status, reply] = answer(path, body && JSON.parse(body));
    return { status, ok: status < 300, headers: { get: () => null }, text: async () => JSON.stringify(reply) };
  },
  document: {
    hidden: false, activeElement: { nodeName: 'BODY' }, addEventListener() {}, querySelector: () => ({}), createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
const run = (code) => vm.runInContext(code, context);
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const main = listed('src/assets.rs').filter((path) => path !== 'page/start.js');
run(main.map((path) => fs.readFileSync(path, 'utf8')).join('\n'));
run(`(() => { ${listed('src/machines.rs').filter((path) => !path.includes('/terminal/')).map((path) => fs.readFileSync(path, 'utf8')).join('\n')} })()`);
run(`draw = () => {}; load = async () => {};
state.phase = 'ready'; state.connection = 'online'; state.unlocked = true;
state.status = { pin_set: true, machines: [['desk', true], ['laptop', false]].map(([name, is_this], id) => ({ id: [id], name, is_this, online: true, agents: [] })), rooms: [], humans: [] };`);
const settled = () => new Promise((ok) => { setTimeout(ok, 5); });

const page = () => run("h('div', null, lateView(diskScript, 'diskPart', machines()[0]))").text;

// Before its script is there, the tab says that it comes.
run('loadScript = () => {};');
assert.match(page(), /Opening/);
run(`(() => { ${fs.readFileSync('page/machine/disk.js', 'utf8')} })()`);
context.live = live;
run('gauges = machinesScript.made.gaugesOf(hex(machines()[0].id)); gauges.live = live;');
assert.match(page(), /10.* free of 100/);
assert.match(page(), /A scan shows what fills the disk/);

// It asks for the last scan, and shows the largest part first.
run("diskScript.made.showDisk(hex(machines()[0].id))");
await settled();
assert.deepEqual(asked.at(-1), { machine: 'desk', about: { disk: { show: { place: null, under: [], levels: 2 } } } });
const shown = page();
assert.match(shown, /What is on \//);
assert(shown.indexOf('home') < shown.indexOf('logs'), shown);
assert.match(shown, /25 %/);
assert.match(shown, /10.* more is used on this disk/);
