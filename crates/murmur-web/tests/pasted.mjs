// What the Human pastes into a message: its card, what stops it, and the line that says
// what happened with it.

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
  cloneNode() { return this; }
  remove() {}
  closest() { return null; }
  get text() { return this.data ?? this.kids.map((kid) => kid.text).join(''); }
  find(matches) { return [...(matches(this) ? [this] : []), ...this.kids.flatMap((kid) => kid.find(matches))]; }
}
const uploads = [];
class Upload {
  constructor() { this.upload = {}; }
  open(how, path) { this.path = path; }
  setRequestHeader() {}
  send(file) { this.file = file; uploads.push(this); }
  abort() { this.onabort(); }
  ends(status, reply) { Object.assign(this, { status, responseText: JSON.stringify(reply) }); this.onload(); }
}
const stored = new Map();
const storage = { getItem: (name) => stored.get(name) ?? null, setItem: (name, value) => stored.set(name, value), removeItem: (name) => stored.delete(name) };
const ROOM = 'a'.repeat(32);
const agent = (name, more = {}) => ({ name, title: '', status: 'idle', folder: `/${name}`, activity: '', since: 1, policy: { policy: 'ask', source: 'default' }, ...more });
const desk = { id: [1], name: 'desk', online: true, is_this: true, facts: { version: '0.6.0', subagents: {}, turns: {} }, round_trip_micros: null, queued: 0, agents: [agent('api'), agent('web')] };
const status = {
  version: '0.6.0', room: 'home', pin_set: false, transfers: [], phones: [], questions: [], approvals: [], changes: [], removed_talks: [], humans: [], invitations: [], popups: 'simple', lead: null,
  machines: [desk], rooms: [{ id: ROOM, name: 'home', owner: null, is_own: true, is_shown: true, has_page: true, machines: 1, online: 1, waiting: 0, agents: [], pin_set: false }],
  tasks: [{ key: 'SHOP-12', title: 'Pay by card', project: 'SHOP', state: 'in_work', marks: [], worker: null, reviewer: null, since: 1, sent: true, seen: '' }],
};
const asked = [];
const replies = {
  status: () => [200, { now: Date.now(), phone: 'phone', unlocked: true, here: false, problems: [], status }], inbox: () => [200, { items: [], more: false }],
  history: () => [200, context.given.items ? context.given.items.toReversed() : []],
};
const fetch = async (path, { body }) => {
  const name = path.replace(/^\/api\/([0-9a-f]{32}\/)?/, '').split('?')[0];
  if (body && name !== 'passes' && name !== 'read') asked.push([name, JSON.parse(body)]);
  const [code, reply] = (replies[name] || (() => [200, null]))();
  return { status: code, ok: code < 300, headers: { get: () => null }, text: async () => JSON.stringify(reply) };
};
const context = vm.createContext({
  Node, File, XMLHttpRequest: Upload, createImageBitmap: async (file) => { if (file.name.includes('broken')) throw new Error(); return { width: 1280, height: 720, close() {} }; }, URL, console, fetch, AbortSignal: {}, setInterval() {}, setTimeout: () => 0, clearTimeout,
  document: {
    hidden: false, activeElement: new Node(), addEventListener() {}, querySelector: () => null, querySelectorAll: () => [],
    createElement: (tag) => Object.assign(new Node(), { tag, getContext: () => ({ drawImage() {} }) }), createElementNS: () => new Node(), createTextNode: (data) => new Node(data), getElementById: () => new Node(),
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

// What is in a file is found out once its card is drawn.
const settle = async (look = () => composer()) => { for (let i = 0; i < 5; i += 1) { look(); await new Promise((done) => { setTimeout(done, 5); }); } };
context.given = status;
run(`Object.assign(state, { connection: 'online', phase: 'ready', view: 'Messages', status: given, overlay: null }); here.id = '${ROOM}'; selectConversation('api@desk')`);
run('openConversation = () => {}');
const composer = () => run("isDrawing = false; composer('api@desk')");
const draft = () => run("draftFor('api@desk')");
const buttons = (name, node = composer()) => node.find((one) => one.tag === 'button' && (one.text === name || one.attributes['aria-label'] === name));
const press = (name, node) => {
  const found = buttons(name, node);
  assert.equal(found.length, 1, `${found.length} times ${name}`);
  assert.ok(found[0].onclick, `${name} cannot be used`);
  found[0].onclick();
};
const paste = ({ text = '', files = [], at = 0 }) => {
  let isTaken = false;
  const [field] = composer().find((one) => one.tag === 'textarea');
  field.onpaste({ clipboardData: { files, items: [], getData: () => text }, target: { selectionStart: at, selectionEnd: at }, preventDefault() { isTaken = true; } });
  return isTaken;
};
const whySend = () => buttons('Send')[0].attributes['data-tip'];
const clear = () => run("talk.drafts.clear(); uploads.waiting.length = 0; uploads.active = 0");
const file = (name, content, type = '', lastModified = 5) => new File([content], name, { type, lastModified });
const DATE = '\\d{4}-\\d\\d-\\d\\d \\d\\d\\.\\d\\d\\.\\d\\d';

// A picture that is no file gets a name with the time, and a card that says what it is.
const bare = () => file('image.png', 'x'.repeat(340000), 'image/png', Date.now());
assert.ok(paste({ files: [bare()] }));
assert.ok(paste({ files: [bare()] }));
await settle();
const names = draft().files.map(({ name }) => name);
assert.match(names[0], new RegExp(`^Picture ${DATE}\\.png$`));
assert.notEqual(names[0], names[1]);
if (names[1].slice(0, 27) === names[0].slice(0, 27)) assert.match(names[1], / 2\.png$/);
assert.match(composer().text, /Picture, 1280 × 720, 340 kB, 0%/);
assert.match(uploads[0].path, /upload\?name=Picture/);
assert.equal(whySend(), 'The files are still being uploaded');
for (const one of uploads) one.ends(200, 'f'.repeat(32));
await settle();
assert.equal(whySend(), 'Enter');
assert.match(composer().text, /Picture, 1280 × 720, 340 kB/);
assert.doesNotMatch(composer().text, /%/);
// A press opens it in the viewer. One that is changed there is attached too.
run('viewerScript.made = { open: (...all) => { globalThis.opened = all; } }');
press(`Open ${names[1]}`);
await settle();
const [files, at, more] = context.opened;
assert.deepEqual([files.map(({ name }) => name).join(), at, more.word, more.whyNot()], [names.join(), 1, 'Attach to message', null]);
more.attach(run('usable([given])', context.given = new File(['y'], 'Picture changed.png', { type: 'image/png' })));
assert.equal(draft().files.length, 3);
assert.equal(draft().files[2].name, 'Picture changed.png');
press('Remove Picture changed.png');

assert.equal(run("conversationPreview('api@desk', null)"), 'Draft: 2 files');

// A text with a picture of it is a text, and so is a short one.
clear();
assert.equal(paste({ text: 'A cell', files: [bare()] }), false);
assert.equal(paste({ text: 'x'.repeat(20000) }), false);
assert.equal(draft().files.length, 0);
// The address of a copied file does not hide the file.
assert.ok(paste({ text: '/home/ann/a.txt', files: [file('a.txt', 'one\ntwo\n', 'text/plain')] }));
await settle();
assert.match(composer().text, /a\.txtText, 2 lines, 8 B/);
// The same one again is not attached, and the line about it goes with the next change.
paste({ files: [file('a.txt', 'one\ntwo\n', 'text/plain')] });
assert.equal(draft().files.length, 1);
assert.match(composer().text, /This file is already attached/);
run("attach('api@desk', usable([given[0], given[1]]))", context.given = [file('a.txt', 'one\ntwo\n', 'text/plain'), file('a.txt', 'one\ntwo\n', 'text/plain')]);
assert.match(composer().text, /2 files were already attached/);
composer().find((one) => one.tag === 'textarea')[0].oninput({ target: { value: 'Hi', selectionStart: 2 } });
assert.doesNotMatch(composer().text, /already attached/);

// Nothing at all says so, also in an empty field.
clear();
assert.equal(paste({}), false);
assert.match(composer().text, /There is nothing on the clipboard that can be attached/);

// A long text becomes a file, and can go into the message where the cursor was.
clear();
run("talk.drafts.set('api@desk', { ...newDraft(), text: 'Before after' })");
const long = 'word '.repeat(5000);
assert.ok(paste({ text: long, at: 7 }));
await settle();
assert.match(draft().files[0].name, new RegExp(`^Pasted text ${DATE}\\.txt$`));
assert.equal(draft().text, 'Before after');
assert.match(composer().text, /Your text is long, so it is attached as a file/);
press('Put it in the message');
assert.equal(draft().text, `Before ${long}after`);
assert.equal(draft().files.length, 0);
assert.doesNotMatch(composer().text, /Your text is long/);
clear();
paste({ text: 'x'.repeat(200001) });
assert.match(composer().text, /Your text is long/);
assert.equal(buttons('Put it in the message').length, 0);

// An empty file can be sent, and the card says that it is empty.
clear();
paste({ files: [file('empty.log', '')] });
uploads.at(-1).ends(200, 'f'.repeat(32));
await settle();
assert.match(composer().text, /This file is empty/);
assert.equal(whySend(), 'Enter');

// One that was not uploaded says so, stops the message, and can be tried again.
clear();
paste({ files: [file('plan.pdf', 'x'.repeat(3000000))] });
assert.match(composer().text, /plan\.pdfFile, 3(\.0)? MB/);
uploads.at(-1).ends(500, { code: 'x', message: 'The disk is full', why: 'w', fix: 'f' });
await settle();
assert.match(composer().text, /It was not uploaded/);
assert.equal(whySend(), 'A file cannot be sent. Remove it first');
const before = uploads.length;
press('Try again');
assert.equal(uploads.length, before + 1);
uploads.at(-1).ends(200, 'f'.repeat(32));
await settle();
assert.doesNotMatch(composer().text, /It was not uploaded/);
assert.equal(whySend(), 'Enter');
// One that is gone cannot be tried again.
clear();
const gone = file('gone.pdf', 'x');
gone.slice = () => ({ arrayBuffer: async () => { throw Object.assign(new Error(), { name: 'NotFoundError' }); } });
paste({ files: [gone] });
uploads.at(-1).onerror();
await settle();
assert.match(composer().text, /It is not there any more/);
assert.equal(buttons('Try again').length, 0);
assert.equal(whySend(), 'A file cannot be sent. Remove it first');

// Many have their sum above them, and go at once.
clear();
paste({ files: ['a', 'b', 'c'].map((name) => file(name, 'x')) });
assert.equal(buttons('Remove all').length, 0);
paste({ files: [file('d', 'xx')] });
assert.match(composer().text, /4 files, 5 B/);
press('Remove all');
assert.equal(draft().files.length, 0);
paste({ files: Array.from({ length: 259 }, (_, n) => file(`f${n}`, 'x')) });
assert.equal(draft().files.length, 256);
assert.match(composer().text, /A message can have 256 files\. 3 were left out/);

// The files of a message that is sent, or that gets other words, stay as they are.
for (const more of ['sending: true', "edit: { messages: [], before: '', files: 1 }"]) {
  clear();
  run(`talk.drafts.set('api@desk', { ...newDraft(), text: 'Hi', ${more} })`);
  assert.ok(paste({ files: [bare()] }));
  assert.equal(draft().files.length, 0);
  assert.match(composer().text, /The files of a sent message stay as they are/);
}

// The message that murmur gives to an agent itself takes the same.
run(`(() => { ${code(listed('src/more.rs'))} })()`);
run('globalThis.sheet = lazy.made.routeEdit()');
const routed = () => run('h("div", null, sheet.view(sheet))');
routed().find((one) => one.tag === 'textarea')[0].onpaste({ clipboardData: { files: [bare()], items: [], getData: () => '' }, target: {}, preventDefault() {} });
await settle(routed);
assert.match(routed().text, /Picture, 1280 × 720, 340 kB/);

console.log('what is pasted is shown, checked and explained');
