// The controls that several screens share: what they do when pressed, by keys
// and by mouse, and what a screen reader says. The contents are in gallery.js.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(name, data) { Object.assign(this, { nodeName: name, data, kids: [], attributes: {}, style: { setProperty() {} } }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  addEventListener() {}
  cloneNode() { return this; }
  remove() {}
  matches() { return false; }
  contains() { return false; }
  focus() {}
  scrollIntoView() {}
  getBoundingClientRect() { return { top: this.top ?? 0 }; }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(''); }
  get all() { return [this, ...this.kids.flatMap((kid) => kid.all)]; }
}
const timers = [];
const known = new Map();
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const context = vm.createContext({
  Node, URL, console, AbortSignal: {}, setInterval() {}, clearTimeout() {},
  setTimeout(run, after) { timers.push({ run, after }); },
  document: {
    hidden: false, activeElement: new Node('BODY'), addEventListener() {}, querySelector: () => ({}),
    createElement: (name) => new Node(name), createElementNS: (_, name) => new Node(name), createTextNode: (data) => new Node('#text', data),
    getElementById: (id) => known.get(id) || (id.startsWith('scroll-') ? null : new Node('DIV')),
    documentElement: { dataset: {}, style: { setProperty() {} } }, body: new Node('BODY'),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  addEventListener() {}, requestAnimationFrame() {}, EventSource: class { close() {} },
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
const listed = [...fs.readFileSync('src/assets.rs', 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
vm.runInContext([...listed.slice(0, -1), 'page/kit/versions.js', 'tests/gallery.js'].map((path) => fs.readFileSync(path, 'utf8')).join('\n'), context);
const run = (code) => vm.runInContext(code, context);
const { gallery } = context;
const { shop } = gallery;
// It is in start.js, which needs a whole browser.
context.draw = () => {};
run("state.connection = 'open'; state.status = { room: 'home', machines: [], problems: [] }");
assert.equal(run('blocked()'), null);

const draw = (code) => run(`h('div', null, ${code})`);
const view = () => draw('gallery.view()');
const sheet = () => draw('state.overlay && overlayView(state.overlay)');
const nameOf = (node) => node.attributes['aria-label'] || node.text;
const find = (tree, name) => tree.all.find((node) => node.nodeName === 'button' && nameOf(node) === name) || assert.fail(`no button "${name}"`);
const byId = (tree, id) => tree.all.find((node) => node.attributes.id === id) || assert.fail(`nothing is called ${id}`);
const press = (tree, name) => find(tree, name).onclick();
const focused = () => run('focusNext');
const write = (tree, id, value) => byId(tree, id).oninput({ target: { value } });
const key = (tree, id, name, more = {}) => {
  let stopped = 0;
  byId(tree, id).onkeydown({ key: name, preventDefault() { stopped += 1; }, stopPropagation() { stopped += 1; }, ...more });
  return stopped === 2;
};
const said = () => shop.said.splice(0).join();

// Everything that can be pressed or written in has a name, and no two the same.
for (const tree of [view(), draw('overlayView(gallery.changeOfRoom())'), draw('overlayView(gallery.leaving())')]) {
  const usable = tree.all.filter(({ nodeName }) => ['button', 'input', 'textarea'].includes(nodeName));
  const names = usable.map((node) => nameOf(node).trim());
  assert.ok(names.every(Boolean), names.join());
  assert.deepEqual(names.filter((name, index) => names.indexOf(name) !== index), []);
}

// A page with parts: a button for each, and the one that is read is marked.
const current = () => view().all.filter((node) => node.attributes['aria-current'] === 'true').map((node) => node.text);
assert.deepEqual(current(), ['About']);
const place = Object.assign(new Node('DIV'), { scrollTop: 300, clientHeight: 500, scrollHeight: 2000 });
known.set('scroll-room', place);
[['about', -300], ['members', -100], ['name', 10], ['plane', 400], ['versions', 900]].forEach(([id, top]) => known.set(`part-${id}`, Object.assign(new Node('SECTION'), { top })));
assert.deepEqual(current(), ['Name']);
place.scrollTop = 1500;
assert.deepEqual(current(), ['Versions'], 'the last part can be too short to reach the top');
press(view(), 'Tasks');
assert.deepEqual(current(), ['Tasks'], 'the part that was chosen is marked, wherever it ends up');
place.scrollTop = 0;
assert.deepEqual(current(), ['Name'], 'until the Human scrolls');

// A value is changed where it is.
press(view(), 'Edit Purpose');
assert.equal(focused(), 'purpose-field');
write(view(), 'purpose-field', ' Sell tea. ');
assert.ok(key(view(), 'purpose-field', 'Escape'));
assert.equal(shop.purpose, 'Sell our coffee online, in three countries.');
assert.equal(focused(), 'purpose-edit');
press(view(), 'Edit Purpose');
write(view(), 'purpose-field', ' Sell tea. ');
assert.ok(!key(view(), 'purpose-field', 'Enter', { isComposing: true }));
assert.ok(key(view(), 'purpose-field', 'Enter'));
assert.equal(shop.purpose, 'Sell tea.');
// With several lines, Enter begins the next one.
press(view(), 'Edit Rules');
write(view(), 'rules-field', 'One.');
assert.ok(!key(view(), 'rules-field', 'Enter'));
assert.ok(key(view(), 'rules-field', 'Enter', { ctrlKey: true }));
assert.equal(shop.rules, 'One.');
press(view(), 'Put back: Rules');
assert.equal(said(), 'back');

// A field says what is wrong, why, and what would be right. It keeps what was typed.
const below = () => byId(view(), 'agent-name-said').text;
assert.equal(byId(view(), 'agent-name').attributes['aria-invalid'], 'true');
assert.equal(byId(view(), 'agent-name').attributes['aria-describedby'], 'agent-name-said');
assert.equal(byId(view(), 'agent-name-said').attributes['aria-live'], 'polite');
assert.match(below(), /"lead" has a meaning already.*It always means the agent that leads/);
write(view(), 'agent-name', 'My Name');
assert.equal(byId(view(), 'agent-name').value, 'My Name');
press(view(), 'Use my-name');
assert.equal(shop.name, 'my-name');
assert.equal(focused(), 'agent-name');
assert.equal(byId(view(), 'agent-name').attributes['aria-invalid'], undefined);
assert.match(below(), /It becomes its address/);
write(view(), 'agent-name', '');
assert.equal(byId(view(), 'agent-name').attributes['aria-invalid'], undefined, 'nothing typed is not a mistake yet');
assert.match(below(), /A name is needed/);

// The sheet: the focus is on what changes nothing, and only the yes does it.
press(view(), 'Change');
assert.equal(focused(), 'ask-later');
assert.match(sheet().text, /This is done on desk.*Not now.*No.*Yes, change it$/);
for (const name of [...'yan', 'Enter']) assert.ok(!run('overlayKey')({ key: name }), name);
assert.ok(run('state.overlay'));
press(sheet(), 'Not now');
assert.equal(run('state.overlay'), null);
assert.equal(said(), '');
press(view(), 'Change');
press(sheet(), 'No');
assert.equal(said(), 'no');
press(view(), 'Change');
press(sheet(), 'Yes, change it');
assert.equal(said(), 'yes');
// What cannot be undone needs the name.
press(view(), 'Leave');
assert.equal(find(sheet(), 'Leave the room').onclick, undefined);
write(sheet(), 'ask-typed', 'shop');
press(sheet(), 'Leave the room');
assert.equal(said(), 'left');

// Roles.
press(view(), 'reviewer');
assert.deepEqual([...shop.roles], ['worker', 'reviewer']);
assert.equal(find(view(), 'reviewer').attributes['aria-pressed'], 'true');
press(view(), 'worker');
assert.deepEqual([...shop.roles], ['reviewer']);

// Steps say how they went without their colour.
const list = view().all.filter(({ nodeName }) => nodeName === 'li').filter((node) => /^step /.test(node.attributes.class));
assert.match(list[0].text, /AddressDone/);
assert.equal(list[1].attributes['aria-current'], 'step');
assert.match(list[1].text, /KeyProblem/);

// Versions.
const versions = () => byId(view(), 'part-versions');
for (const name of ['Update build-box', 'Try again to update studio', 'Ask Ann to update tablet', 'Not now', 'Update all to 0.4.0']) press(versions(), name);
assert.equal(said(), 'one build-box,one studio,ask tablet,later,all');
assert.match(versions().text, /2 messages wait until laptop has 0\.4\.0/);
assert.ok(!versions().all.some((node) => /laptop|station|desk/.test(node.attributes['aria-label'] || '') && node.nodeName === 'button'));

// A menu of actions, and the way back.
press(view(), 'More for shop');
const { options, choose, isActions } = run('state.menu');
assert.ok(isActions);
assert.equal(options[2][4], 'Only possible at desk');
run('closeMenu()');
choose('Remove chat');
assert.equal(focused(), 'undo');
press(view(), 'Undo');
assert.equal(said(), 'removed,undone');
assert.equal(run('state.undo'), null);
// It goes by itself, but not from under the pointer.
choose('Remove chat');
known.set('undo-line', Object.assign(new Node('DIV'), { matches: () => true }));
timers.pop().run();
assert.ok(run('state.undo'));
known.delete('undo-line');
timers.pop().run();
assert.equal(run('state.undo'), null);
assert.equal(said(), 'removed');

// The window says the same.
const folder = '../murmur-window/src/kit/';
const rust = ['sections', 'edits', 'ask', 'versions', 'steps', 'undo'].map((name) => fs.readFileSync(`${folder}${name}.rs`, 'utf8')).join('\n').replace(/\\\n\s*/g, '');
for (const words of [
  'Not set', 'Edit', 'Save', 'Cancel', 'Use {', 'Not now', 'Still as before: ', 'An agent could have written this reason. Say yes only if you want it yourself.',
  'This is done on ', 'Different versions', 'Some things wait until every machine has it.', 'Update all to ', 'Nothing is left to update from here', 'This machine',
  'Away for ', 'Newest', 'Updating', 'When it is back', ' was asked', ' to update', 'Try again', 'Done', 'Problem', 'Undo', 'Dismiss', 'It keeps you from doing this by mistake.',
]) assert.ok(rust.includes(words), `the window does not say "${words}"`);
