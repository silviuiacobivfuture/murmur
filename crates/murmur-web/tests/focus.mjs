// Where the keys go when a menu or a dialog opens and closes, and that a view has one
// strong button.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const focused = [];
const known = new Map();
const thing = (id) => ({ id, focus() { focused.push(id); }, append() {}, addEventListener() {}, setAttribute() {}, style: { setProperty() {} } });
let strong = [];
let isReady = false;
const context = vm.createContext({
  URL, console, setInterval() {}, setTimeout() {}, clearTimeout() {}, AbortController, requestAnimationFrame() {},
  document: {
    createElement: () => thing(''), createElementNS: () => thing(''), createTextNode: () => thing(''), addEventListener() {},
    getElementById: (id) => (isReady ? known.get(id) ?? null : thing(id)), querySelectorAll: () => strong,
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, innerWidth: 1280,
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', href: 'https://desk.example/' },
});
context.window = context;
const listed = [...fs.readFileSync('src/assets.rs', 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path);
const start = listed.pop();
// Only the one function of the last file: the rest of it starts the page.
const own = fs.readFileSync(start, 'utf8').match(/function oneStrong\(\) \{[\s\S]*?\n\}/)[0];
vm.runInContext(`${listed.map((path) => fs.readFileSync(path, 'utf8')).join('\n')}\nfunction draw() {}\n${own}`, context);
const run = (code) => vm.runInContext(code, context);
isReady = true;

// A menu gives the keys back to its button before anything else opens. So a dialog that
// opens from it knows where to go back to.
known.set('room-menu', thing('room-menu'));
run("state.menu = { id: 'room-menu' }; closeMenu()");
assert.deepEqual(focused, ['room-menu']);
assert.equal(run('state.menu'), null);
run('closeMenu()');
assert.equal(focused.length, 1, 'without a menu nothing moves');

// A dialog that names no first field opens too.
run("openOverlay({ kind: 'nobody wrote this one' })");
assert.equal(run('state.overlay.kind'), 'nobody wrote this one');
assert.equal(run('focusNext'), null);

// Without the server the line above the views still says how old the view is.
run("state.connection = 'offline'; state.status = { machines: [], rooms: [], approvals: [], questions: [], dialogs: [], transfers: [], phones: [] }; state.view = 'Home'; takeovers = () => []; state.seen = now() - 5 * MINUTE");
assert.match(run('topThings()[0][2]'), /^Not connected\. You see how it was 5 min ago$/);

// One strong button: the first that can be pressed now.
const button = (classes, { isDisabled = false, isLater = false } = {}) => {
  const has = new Set(classes);
  return { has, getAttribute: () => (isDisabled ? 'true' : null), closest: () => (isLater ? {} : null), classList: { toggle: (name, on) => (on ? has.add(name) : has.delete(name)) } };
};
const look = () => strong.map(({ has }) => has.has('primary'));
strong = [button(['primary'], { isDisabled: true }), button(['primary'], { isLater: true }), button(['primary']), button(['primary'])];
run('oneStrong()');
assert.deepEqual(look(), [true, false, true, false]);
// Again with what the last drawing left: nothing changes.
run('oneStrong()');
assert.deepEqual(look(), [true, false, true, false]);
// The strong one goes, and the next takes its place.
strong.splice(2, 1);
run('oneStrong()');
assert.deepEqual(look(), [true, false, true]);
// In a locked view the unlock is the strong one, also below another.
strong = [button(['primary']), Object.assign(button(['primary']), { id: 'unlock-part' })];
run('oneStrong()');
assert.deepEqual(look(), [false, true]);
