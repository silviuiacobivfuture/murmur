// Sounds on the page: when it says that the Human is there, that it plays only what is
// for it, once, and the settings.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(data) { Object.assign(this, { data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener() {}
  getBoundingClientRect() { return { top: 0 }; }
  querySelectorAll() { return []; }
  cloneNode() { return this; }
  remove() {}
  get text() { return this.data ?? [this.attributes['aria-label'], ...this.kids.map((kid) => kid.text)].join('\n'); }
}

const asked = [];
const played = [];
const listeners = {};
const listen = (name, then) => { (listeners[name] ||= []).push(then); };
const given = {
  settings: { on: true, chosen: { needs: null }, quiet: { from: 1320, to: 420 }, not_in_front: false, paused_until: 0 }, chosen: 'laptop', silence: null, plays: { machine: 'desk', page: 'my-phone', why: 'used' },
  machines: [{ name: 'desk', is_this: true, online: true, volume: 45 }, { name: 'laptop', online: true, volume: null }, { name: 'nas', online: false, volume: null }],
};
class Audio {
  state = 'suspended';
  async resume() { this.state = 'running'; }
  createBufferSource() { return { connect: (next) => next, start() { played.push(this.buffer); } }; }
  createGain() { return { gain: {}, connect: () => {} }; }
  async decodeAudioData() { return 'a sound'; }
}
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const context = vm.createContext({
  Node, URL, console, AbortSignal: {}, setInterval() {}, setTimeout, clearTimeout, AudioContext: Audio,
  fetch: async (path, options) => {
    if (path.startsWith('/sounds/')) return { ok: true, arrayBuffer: async () => path };
    const body = options?.body ? JSON.parse(options.body) : null;
    asked.push([path, body]);
    return { status: 200, ok: true, headers: { get: () => null }, text: async () => JSON.stringify(body?.ask === 'show' ? given : null) };
  },
  document: {
    hidden: false, hasFocus: () => true, activeElement: { nodeName: 'BODY' }, addEventListener: listen, querySelector: () => ({}), createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: (data) => new Node(data),
    getElementById: () => new Node(), documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node(),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener: listen, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280, innerHeight: 800,
});
context.window = context;
const listed = (file) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => fs.readFileSync(path, 'utf8')).join('\n');
const run = (code) => vm.runInContext(code, context);
run(listed('src/assets.rs'));
context.document.getElementById = (name) => (['overlay', 'menu', 'said'].includes(name) ? new Node() : null);
run(`(() => { ${listed('src/sounds.rs')} })()`);
const settled = () => new Promise((ok) => { setTimeout(ok, 20); });
await settled();
run('state.phase = "ready"; state.connection = "online"; state.status = { machines: [], rooms: [], pin_set: false }; draw = () => {}');
const about = (ask) => asked.filter(([path, body]) => path === '/api/asks/sounds' && body.ask === ask).map(([, body]) => body);

// It cannot play before the first touch, and says so.
run('soundScript.made.tellPresence()');
await settled();
assert.equal(about('here').length, 1);
const [{ place, front, ready }] = about('here');
assert.ok(place);
assert.deepEqual([front, ready], [true, false]);
for (const touch of listeners.pointerup) await touch({});
await settled();
assert.equal(about('here').at(-1).ready, true);
// One that left the front says it once.
const before = about('here').length;
context.document.hasFocus = () => false;
run('soundScript.made.tellPresence(); soundScript.made.tellPresence()');
await settled();
assert.equal(about('here').length, before + 1);
assert.equal(about('here').at(-1).front, false);
context.document.hasFocus = () => true;

// Only what is for this page, and that once, although each room of the machine tells it.
const heard = async (whose, id) => { run(`heard(${JSON.stringify({ activity: 'sound', place: whose, id, sound: 'call', quiet: false })})`); await settled(); };
await heard('another page', 1);
assert.deepEqual([played, about('played')], [[], []]);
await heard(place, 2);
await heard(place, 2);
assert.deepEqual([played, about('played')], [['a sound'], [{ ask: 'played', id: 2, done: true }]]);
// Without a volume it says at once that it did not, so that a machine plays.
run('prefs.volume = 0');
await heard(place, 3);
assert.equal(played.length, 1);
assert.deepEqual(about('played').at(-1), { ask: 'played', id: 3, done: false });

run('prefs.volume = 60');
const settings = async () => { run('soundScript.made.soundSettings()'); await settled(); return run("h('div', null, soundScript.made.newsSettings(), soundScript.made.soundSettings(), soundScript.made.quietSettings())").text; };
const shown = await settings();
for (const one of [
  'The next sound plays on the page on my-phone: you used it last.', 'Machine that plays: laptop', 'Volume on desk: 45 %', 'It did not answer. Its murmur can be too old', 'Offline', 'This page', 'Can play while you look at it',
  'A task needs you: No sound', 'Another person needs you: Call', 'A task is finished: No sound', 'Quiet from: 22:00', 'Quiet to: 07:00',
]) assert.ok(shown.includes(one), `${one} in ${shown}`);
assert.ok(!shown.includes('Play a sound on laptop'));
// Another machine plays and sets its volume by the request that the protocol has.
const there = run("soundScript.made.thereAsk({ name: 'laptop' }, { ask: 'volume', volume: 30 })");
assert.equal(JSON.stringify(there.body), JSON.stringify({ ask: 'do', machine: 'laptop', change: { request: 'sounds', ask: 'volume', volume: 30 } }));
// What the usual choices do not have is typed below them.
const typing = (id, text) => run(`edits.set('${id}', ${JSON.stringify(text)}); h('div', null, soundScript.made.soundSettings(), soundScript.made.quietSettings())`);
for (const [id, text, name] of [['volume-of-page', '101', 'Volume on this page'], ['quiet-hours', '24:00-07:00', 'Quiet hours'], ['pause-for', '8d', 'No sound for']]) {
  const field = typing(id, text).text;
  assert.ok(field.includes(name) && field.includes('Write '), field);
  run(`edits.delete('${id}')`);
}
run('soundScript.made.pauseSounds()');
await settled();
const { change } = about('set')[0];
assert.equal(change.set, 'pause');
assert.ok(Math.abs(change.until - Date.now() - 3600000) < 5000);
console.log('ok');
process.exit(0);
