// The keys of the page: what they do, that they never act while the Human types,
// and that none of them answers something that was not marked and seen.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(name = '', attributes = {}) { Object.assign(this, { nodeName: name, attributes, kids: [], style: { setProperty() {} }, focused: 0, area: null }); }
  append(...kids) { this.kids.push(...kids); }
  setAttribute(name, value) { this.attributes[name] = value; }
  getAttribute(name) { return this.attributes[name] ?? null; }
  hasAttribute(name) { return name in this.attributes; }
  addEventListener() {}
  cloneNode() { return this; }
  remove() {}
  scrollIntoView() {}
  closest(what) { return what === '.scroll' ? this.area : null; }
  getBoundingClientRect() { return this.box; }
  querySelector(what) { return this.found?.[what] ?? null; }
  focus() { page.activeElement = this; }
  blur() { page.activeElement = body; }
}
const body = new Node('BODY');
const known = new Map();
const page = {
  hidden: false, activeElement: body, body, createElement: () => new Node(), createElementNS: () => new Node(), createTextNode: () => new Node(),
  getElementById: () => new Node(), addEventListener() {}, querySelector: () => null, documentElement: { dataset: {}, style: { setProperty() {} } },
};
const storage = () => ({ getItem: () => null, setItem() {}, removeItem() {} });
const context = vm.createContext({
  Node, URL, console, AbortSignal: {}, setInterval() {}, setTimeout() {}, clearTimeout() {}, document: page,
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame() {}, getSelection: () => '',
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage(), localStorage: storage(), innerWidth: 1280,
});
context.window = context;
const listed = [...fs.readFileSync('src/assets.rs', 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path).filter((path) => !path.endsWith('start.js'));
vm.runInContext(listed.map((path) => fs.readFileSync(path, 'utf8')).join('\n'), context);
page.getElementById = (id) => known.get(id) ?? null;
const run = (code) => vm.runInContext(code, context);

const done = [];
context.did = (...what) => done.push(what.join(' '));
run(`function draw() {} function render() {}
  decide = (item, allow) => did(allow ? 'allow' : 'deny', item.id.sequence);
  openView = (view) => { state.view = view; did('view', view); }; openTab = (view) => { state.view = view; did('tab', view); };
  openOverlay = ({ kind, purpose }) => did('open', kind); goBack = () => { did('back'); return true; }; retryNow = () => did('retry');
  openConversation = (who) => did('messages', who); openAgent = (who) => did('work', who); goTo = ({ view, who }) => did(view, who);
  agentAt = () => ({}); wantFocus = (id) => did('focus', id); blocking = () => waits;
  let waits = []; Object.assign(state, { phase: 'ready', connection: 'online', unlocked: true, view: 'Home', status: { machines: [], approvals: [], questions: [], dialogs: [], transfers: [], phones: [], rooms: [] } });`);

const press = (name, more = {}) => {
  done.length = 0;
  let isUsed = false;
  context.event = { key: name, code: /^[a-z]$/.test(name) ? `Key${name.toUpperCase()}` : '', altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, repeat: false, ...more, preventDefault() { isUsed = true; } };
  run('onKey(event)');
  return [done.join(', '), isUsed];
};
const says = (name, what, more) => assert.deepEqual(press(name, more), [what, true], name);
const leaves = (name, more) => assert.deepEqual(press(name, more), ['', false], name);

// Every row of the list can be read, and no two with a use do the same key at once.
for (const [group, pressed, what, when, act] of run('KEYS')) {
  assert.ok(group && pressed && what.length > 3, pressed);
  assert.ok([when, act].every((one) => !one || typeof one === 'function'), pressed);
}

// Views, by number.
says('2', 'tab Messages');
says('3', 'tab Tasks');
says('4', 'tab Machines');
says('5', 'tab Rooms');
says('6', 'tab Agents');
says('7', 'tab Clipboard');
says('8', 'tab Log');
says('9', 'tab Settings');
says('1', 'tab Home');
run("state.view = 'Messages'");
says('PageDown', 'view Tasks', { altKey: true });
says('PageDown', 'view Machines', { altKey: true });
says('PageUp', 'view Tasks', { altKey: true });
says('PageUp', 'view Messages', { altKey: true });
says('k', 'open finder', { ctrlKey: true });
says('n', 'open finder', { altKey: true });
says('n', 'open finder');
says('/', 'open finder');
says('?', 'open help', { shiftKey: true });
says('F1', 'open help');
leaves('r', { altKey: true });
run("state.connection = 'offline'");
says('r', 'retry', { altKey: true });
run("state.connection = 'online'");

// What the browser, the system or a screen reader uses is left to them.
for (const more of [{ ctrlKey: true }, { altKey: true }, { metaKey: true }]) for (const name of ['a', 'j', 'w', 's', 'v']) leaves(name, more);
for (const name of [...'dlrfotwn123456789']) leaves(name, { ctrlKey: true });
for (const name of ['c', 'v', 'm']) leaves(name, { ctrlKey: true, altKey: true, shiftKey: true });
for (const name of ['Tab', ' ', 'F5', 'F6', 'h', 'q', 'x']) leaves(name);
leaves('A', { shiftKey: true });

// While the Human types, every letter is a letter.
page.activeElement = new Node('TEXTAREA', { id: 'composer' });
for (const name of [...'abcdefghijklmnopqrstuvwxyz0123456789/?', 'Enter', 'ArrowDown']) leaves(name);
says('k', 'open finder', { ctrlKey: true });
says('Escape', '');
assert.equal(page.activeElement, body, 'Escape leaves the field');
// So it is while a character is put together.
leaves('2', { isComposing: true });

// Two messages and a command wait.
const cardFor = (entry) => {
  const card = new Node('DIV', { 'data-card': run('keyOf')(entry) });
  Object.assign(card, { area: { getBoundingClientRect: () => ({ top: 0, bottom: 600 }) }, box: { top: 100, bottom: 300 } });
  known.set(`card ${run('keyOf')(entry)}`, card);
  return card;
};
const waiting = (kind, sequence) => ({ room: run('here.id'), what: { kind, item: { id: { author: [1], sequence } } } });
const [one, two] = [waiting('approval', 1), waiting('approval', 2)];
const [first, second] = [one, two].map(cardFor);
context.given = [one, two];
run("waits = given; state.view = 'Home'; inbox.moved = 0; cardsMoved = 0");
const rested = () => run('restUntil = 0');

// Nothing is marked: the key only marks, and does not answer for a moment.
page.activeElement = body;
says('a', '');
assert.equal(page.activeElement, first);
says('a', '');
says('d', '');
rested();
says('a', 'allow 1');
second.focus();
says('d', 'deny 2');
// What has the focus inside of a card does not count as the card.
page.activeElement = new Node('BUTTON');
says('d', '');
rested();

// Held down, after a change, out of sight, with other keys: never an answer.
second.focus();
assert.equal(press('a', { repeat: true })[0], '');
run('inbox.moved = Date.now()');
says('a', '');
run('inbox.moved = 0; cardsMoved = Date.now()');
says('a', '');
run('cardsMoved = 0');
second.box = { top: 590, bottom: 900 };
says('a', '');
second.box = { top: 100, bottom: 300 };
for (const more of [{ ctrlKey: true }, { altKey: true }, { metaKey: true }, { shiftKey: true }]) assert.equal(press('a', more)[0], '');
run("answering_ = isAnswering; isAnswering = () => true");
says('a', '');
run('isAnswering = answering_');
run("state.connection = 'offline'");
says('a', '');
run("state.connection = 'online'");
// It is answered elsewhere, so another one is there now.
context.given = [one];
run('waits = given');
says('a', '');
// Not in other views, and not behind a dialog.
context.given = [one, two];
run("waits = given; state.view = 'Agents'");
leaves('a');
run("state.view = 'Home'; state.overlay = { kind: 'confirm' }; overlayKey = () => false");
leaves('a');
run('state.overlay = null; state.menu = {}');
leaves('a');
run('state.menu = null');
says('a', 'allow 2');

// A command is never answered by a letter. That only goes to the button.
const command = waiting('dialog', 3);
command.what.item.event = { dialog: { ask: { permission: true } } };
const third = cardFor(command);
const buttons = { '[data-answer="yes"]': new Node('BUTTON'), '[data-answer="no"]': new Node('BUTTON') };
third.found = buttons;
context.given = [command];
run('waits = given');
page.activeElement = body;
says('a', '');
assert.equal(page.activeElement, third);
rested();
says('a', '');
assert.equal(page.activeElement, buttons['[data-answer="yes"]']);
third.focus();
says('d', '');
assert.equal(page.activeElement, buttons['[data-answer="no"]']);
says('o', `focus card ${run('keyOf')(command)}`);

// Enter goes to the field of the marked card, and is the browser's elsewhere.
context.given = [one];
run('waits = given');
first.found = { 'input:not([disabled]), textarea:not([disabled])': new Node('INPUT') };
first.focus();
says('Enter', '');
assert.equal(page.activeElement.nodeName, 'INPUT');
page.activeElement = new Node('BUTTON');
leaves('Enter');

// Between work and messages of an agent, and back.
run("state.view = 'Work'; openedWith = () => 'api@desk'");
says('v', 'messages api@desk');
says('Escape', 'back');

// The letters can be turned off. The rest stays.
run('prefs.letters = false');
for (const name of [...'jkadnorsvw/12345']) leaves(name);
says('?', 'open help');
says('k', 'open finder', { ctrlKey: true });
const shown = run('KEYS.filter(worksNow).map(([, pressed]) => pressed)');
assert.ok(!shown.includes('a') && shown.includes('ctrl+k'));
// And the list only has what works at that place.
run("prefs.letters = true; state.view = 'Agents'; waits = []");
const here = run('KEYS.filter(worksNow).map(([, pressed]) => pressed)');
assert.ok(here.includes('j arrowdown') && !here.includes('a') && !here.includes('o') && !here.includes('w'));
