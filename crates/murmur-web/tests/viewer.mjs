// The viewer: each kind of file, the search, the keys, and what a change makes. A file that
// is changed is a new one, and nothing is lost without a question.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

class Node {
  constructor(tag, data) { Object.assign(this, { tag, nodeName: (tag || '').toUpperCase(), tagName: (tag || '').toUpperCase(), data, childNodes: [], attributes: {}, heard: {}, style: { setProperty() {} }, scrollTop: 0, scrollLeft: 0, clientWidth: 900, clientHeight: 600, scrollWidth: 900, scrollHeight: 600, isConnected: false, width: 0, height: 0 }); }
  append(...kids) { for (const kid of kids) { kid.parent = this; this.childNodes.push(kid); } }
  replaceChildren(...kids) { this.childNodes = []; this.append(...kids); }
  setAttribute(name, value) { this.attributes[name] = String(value); if (name === 'src') this.src = String(value); }
  getAttribute(name) { return this.attributes[name] ?? null; }
  removeAttribute(name) { delete this.attributes[name]; }
  addEventListener(name, act) { (this.heard[name] ||= []).push(act); }
  tell(name, event = {}) { for (const act of this.heard[name] || []) act({ preventDefault() {}, ...event }); }
  getBoundingClientRect() { return { top: 0, left: 0, bottom: 600, right: 900, width: this.width || 900, height: this.height || 600 }; }
  querySelectorAll(which) { return this.all((one) => one.tag === 'mark' && (!which.includes('data-hit=') || which.includes(`"${one.attributes['data-hit']}"`)) && (!which.includes('.found-here') || one.isNow)); }
  get classList() { return { add: () => { this.isNow = true; }, remove: () => { this.isNow = false; }, toggle() {} }; }
  get firstChild() { return this.childNodes[0] || null; }
  insertBefore(node) { this.childNodes.push(node); }
  cloneNode() { return this; }
  remove() {} focus() {} scrollBy() {} scrollIntoView() {} setPointerCapture() {} pause() { this.isPaused = true; } load() {} click() { context.clicked = this.attributes; }
  closest() { return null; }
  contains() { return false; }
  getContext() { return new Proxy({}, { get: (_, name) => (...all) => drawn.push([name, ...all]), set: () => true }); }
  toBlob(done, type) { done(new Blob([`${this.width}x${this.height}`], { type })); }
  get text() { return this.data ?? this.childNodes.map((kid) => kid.text).join(''); }
  all(matches) { return [...(matches(this) ? [this] : []), ...this.childNodes.flatMap((kid) => kid.all(matches))]; }
}
const drawn = [];
const watches = [];
class Watch {
  constructor(tell) { Object.assign(this, { tell, seen: new Set() }); watches.push(this); }
  observe(one) { this.seen.add(one); }
  unobserve(one) { this.seen.delete(one); }
  disconnect() { this.seen.clear(); this.isOver = true; }
}
const asked = [];
const answers = new Map();
const fetch = async (path) => {
  asked.push(path);
  const [status, reply] = answers.get(path.replace(/^\/api\//, '').replace(/\?.*/, '')) || [404, { code: 'web.not_offered', message: 'no', why: 'w', fix: 'f' }];
  return { status, ok: status < 300, headers: { get: () => null }, json: async () => reply, text: async () => JSON.stringify(reply), blob: async () => reply };
};
const storage = { getItem: () => null, setItem() {}, removeItem() {} };
const body = new Node('body');
const context = vm.createContext({
  Node, File, Blob, Proxy, AbortController, URL: Object.assign(URL, { createObjectURL: () => 'blob:x', revokeObjectURL() {} }), console, fetch, setInterval() {}, setTimeout: (act) => { setTimeout(act, 0); return 1; }, clearTimeout() {}, XMLHttpRequest: class { constructor() { this.upload = {}; } open() {} setRequestHeader() {} send() {} abort() {} },
  ResizeObserver: Watch, IntersectionObserver: Watch, createImageBitmap: async (file) => { if (file === 'broken') throw new Error('no'); return { width: 400, height: 200, close() {} }; },
  document: {
    hidden: false, activeElement: body, addEventListener() {}, querySelector: () => null, querySelectorAll: () => [], createElement: (tag) => new Node(tag), createElementNS: (_, tag) => new Node(tag), createTextNode: (data) => new Node('', data),
    getElementById: () => new Node('div'), documentElement: { dataset: {}, style: { setProperty() {} } }, body, head: new Node('head'),
  },
  matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame: (act) => { setTimeout(act, 0); }, EventSource: class { close() {} }, AbortSignal: {},
  navigator: { platform: 'Linux', userAgent: '' }, location: { hash: '', pathname: '/', href: 'https://desk.example/' },
  history: { state: null, pushState() {}, replaceState() {} }, sessionStorage: storage, localStorage: storage, innerWidth: 1280,
});
context.window = context;
const code = (file, from = 0, to = undefined) => [...fs.readFileSync(file, 'utf8').matchAll(/"\.\.\/(page\/[^"]+\.js)"/g)].map(([, path]) => path).slice(from, to).map((path) => fs.readFileSync(path, 'utf8')).join('\n');
const run = (text) => vm.runInContext(text, context);
run(`${code('src/assets.rs', 0, -1)}\nfunction draw() {}`);
run(`(() => { ${code('src/chat.rs')} })()`);
run(`(() => { ${code('src/viewer.rs')}
  Object.assign(globalThis, { changedName, coloursOf, piecesOf, hitsIn, writeRows, wayOf, backFrom, cropOf, stepsOf }); })()`);
run("state.phase = 'ready'; state.connection = 'online'; here.id = null");
const settle = async () => { for (let i = 0; i < 4; i += 1) await new Promise((done) => { setTimeout(done, 3); }); };

// The name of a new file says that it was changed, and how often.
for (const [name, ending, page, made] of [
  ['plan.md', null, null, 'plan changed.md'], ['plan changed.md', null, null, 'plan changed 2.md'], ['plan changed 2.md', null, null, 'plan changed 3.md'],
  ['a.tar.gz', null, null, 'a.tar changed.gz'], ['.env', null, null, '.env changed'], ['Makefile', null, null, 'Makefile changed'], ['manual.pdf', '.png', 4, 'manual page 4 changed.png'], ['photo.webp', '.png', null, 'photo changed.png'],
]) assert.equal(context.changedName(name, ending, page), made);

// Colours: what is in a text or a note is no word of the language.
const colours = (text, language) => context.coloursOf(text, language).map(([from, until, kind]) => `${kind}:${text.slice(from, until)}`);
assert.deepEqual([...colours("let a: &'a str = \"fn x\"; // let\nreturn 12;", 'rust')], ['word:let', 'text:"fn x"', 'note:// let', 'word:return', 'number:12']);
assert.deepEqual([...colours('# if\nx = """a\nif""" if 1', 'python')], ['note:# if', 'text:"""a\nif"""', 'word:if', 'number:1']);
assert.deepEqual([...colours('+new\n-old\n same', 'diff')], ['added:+new', 'removed:-old']);
assert.deepEqual([...colours('<a href="x">if</a><!-- b -->', 'html')], ['word:<a', 'text:"x"', 'word:</a', 'note:<!-- b -->']);
assert.deepEqual([...colours('SELECT a FROM b -- x', 'sql')], ['word:SELECT', 'word:FROM', 'note:-- x']);
assert.equal(colours('echo ${#a} a#b', 'shell').length, 0);
// Long and odd ones end soon.
const started = Date.now();
for (const one of ['"'.repeat(200000), '/*'.repeat(100000), '<a'.repeat(100000), "'\\".repeat(100000), 'a.'.repeat(100000), '<!--'.repeat(50000)]) for (const language of ['rust', 'python', 'html', 'javascript', 'sql']) context.coloursOf(one, language);
assert.ok(Date.now() - started < 4000, `${Date.now() - started} ms`);

// A place that is found may begin in one colour and end in another.
const pieces = context.piecesOf('let abc', 0, 7, [[0, 3, 'word']], [[2, 5]]);
assert.deepEqual(JSON.parse(JSON.stringify(pieces)), [{ text: 'le', kind: 'word', hit: null }, { text: 't', kind: 'word', hit: 0 }, { text: ' a', kind: null, hit: 0 }, { text: 'bc', kind: null, hit: null }]);
assert.equal(context.hitsIn('Ab aB', 'ab').length, 2);
assert.equal(context.hitsIn('İab', 'ab').length, 1);

// The rules for a table are those of the computer.
assert.equal(context.writeRows(';', [['a', 'b;c'], ['say "x"', '1\n2'], ['']]), 'a;"b;c"\n"say ""x""";"1\n2"\n\n');

// A place on the canvas is the same place of the picture, however it is turned.
for (let turn = 0; turn < 4; turn += 1) {
  const way = context.wayOf({ x: 10, y: 20, width: 100, height: 50 }, turn, 2);
  const [a, b, c, d, e, f] = way;
  const [x, y] = context.backFrom(way, a * 30 + c * 40 + e, b * 30 + d * 40 + f);
  assert.ok(Math.abs(x - 30) + Math.abs(y - 40) < 1e-9);
  const corner = [a * 10 + c * 20 + e, b * 10 + d * 20 + f];
  assert.ok(corner.every((side) => side >= 0 && side <= 200));
}
assert.equal(context.cropOf([[0, 0], [3, 3]], { x: 0, y: 0, width: 9, height: 9 }), null);
assert.deepEqual({ ...context.cropOf([[50, 60], [-5, 10]], { x: 0, y: 0, width: 40, height: 40 }) }, { x: 0, y: 10, width: 40, height: 30 });

// The sheet itself.
const hash = (n) => new Array(32).fill(n);
const hex = (n) => n.toString(16).padStart(2, '0').repeat(32);
const given = (n, name, media_type = '', size = 100) => ({ hash: hash(n), name, media_type, size });
const view = (n, more) => answers.set(`view/${hex(n)}`, [200, { name: 'x', size: 100, cut: false, exact: true, ...more }]);
view(1, { kind: 'markdown', text: '# Plan\n\n- one\n- two **one**' });
view(2, { kind: 'code', language: 'rust', text: `${'let a = 1;\n'.repeat(450)}fn last() {}\u202e` });
view(3, { kind: 'table', separator: ',', rows: [['Name', 'Price'], ['Coffee', '3'], ['Tea']] });
view(4, { kind: 'pdf', exact: false, pages: Array.from({ length: 14 }, () => [595, 842]) });
view(5, { kind: 'text', text: 'a\r\nb\r\n' });
answers.set(`view/${hex(6)}`, [422, { code: 'view.protected', message: 'this file has a password', why: 'murmur opens only files without a password', fix: 'save it' }]);
view(8, { kind: 'other', exact: false });
answers.set(`picture/${hex(7)}/4096`, [200, 'picture']);
context.attached = [];
context.files = [
  given(1, 'plan.md'), given(2, 'a.rs'), given(3, 'p.csv'), given(4, 'm.pdf'), given(5, 'b.txt'), given(6, 'secret.pdf'), given(7, 'photo.jpg', 'image/jpeg'), given(8, 'x.bin'),
  given(9, 'song.mp3', 'audio/mpeg', 9e8), given(10, 'big.log', 'text/plain', 4e7), given(11, 'none.txt', 'text/plain', 0), given(12, 'drawing.svg', 'image/svg+xml'),
];
view(12, { kind: 'code', language: 'xml', text: '<svg/>' });
const sheet = () => { const node = new Node('div'); node.append(...run('state.overlay.view(state.overlay)').flat(5).filter((one) => one && one.childNodes)); return node; };
const open = async (at) => {
  run(`if (state.overlay) state.overlay = null; viewerScript.made.open(files, ${at}, { word: 'Attach to answer', attach: (made) => attached.push(...made) })`);
  await settle();
  return sheet();
};
const buttons = (name) => sheet().all((one) => one.tag === 'button' && (one.text === name || one.attributes['aria-label'] === name));
const press = async (name) => {
  const [found] = buttons(name);
  assert.ok(found && found.onclick, `${name} cannot be pressed`);
  found.onclick();
  await settle();
};
const key = (name, more = {}) => { context.event = { key: name, preventDefault() {}, ...more }; return run('overlayKey(event)'); };
const stage = () => sheet().all((one) => (one.attributes.class || '').includes('viewer-stage'))[0];
const last = async () => { await settle(); const made = context.attached.at(-1); return [made.name, await made.file.text(), made.file.type]; };

assert.match((await open(0)).text, /plan\.md.*Markdown, 100 B.*Plan.*one.*File 1 of 12/s);
assert.equal(stage().all((one) => one.tag === 'strong').length, 1);
await press('Show its text');
assert.match(stage().text, /# Plan/);
await press('Show its formats');
// The search counts, and goes around.
assert.ok(key('f', { ctrlKey: true }));
sheet().all((one) => one.attributes.id === 'viewer-find')[0].oninput({ target: { value: 'ONE' } });
await settle();
assert.match(sheet().text, /1 of 2/);
await press('The one before');
assert.match(sheet().text, /2 of 2/);
context.document.activeElement = { id: 'viewer-find', nodeName: 'INPUT' };
assert.ok(key('Enter'));
assert.match(sheet().text, /1 of 2/);
assert.ok(key('Escape'));
assert.equal(buttons('Close the search').length, 0);
context.document.activeElement = body;

// A change makes a new file, and closing asks once.
await press('Edit');
assert.match(sheet().text, /Your changes make a new file/);
assert.equal(buttons('Attach to answer')[0].onclick ?? null, null);
const write = (text) => { const field = stage(); field.value = text; field.oninput(); };
write('# Other');
await press('Preview');
assert.match(stage().text, /^Other/);
await press('Write');
run('closeOverlay()');
assert.match(sheet().text, /Your changes are not attached\. Leave them\?/);
assert.ok(key('Escape'));
assert.doesNotMatch(sheet().text, /Leave them/);
assert.ok(key('z', { ctrlKey: true }));
assert.equal(stage().value, '# Plan\n\n- one\n- two **one**');
assert.ok(key('z', { ctrlKey: true, shiftKey: true }));
assert.equal(stage().value, '# Other');
run('closeOverlay()');
await press('Leave the changes');
assert.equal(run('state.overlay'), null);
assert.equal(context.attached.length, 0);
await open(0);
await press('Edit');
write('# New');
await press('Save a copy');
assert.equal(context.clicked.download, 'plan changed.md');
await press('Attach to answer');
assert.deepEqual(await last(), ['plan changed.md', '# New', 'text/plain']);
assert.equal(run('state.overlay'), null);

// Code has the numbers of its lines, and only what is near has colours. Hidden signs go.
await open(1);
assert.match(sheet().text, /Code, rust/);
assert.equal(stage().all((one) => one.attributes.class === 'viewer-numbers').map((one) => one.text.split('\n').length).join(), '200,200,51');
assert.equal(stage().all((one) => one.attributes.class === 'code-word').length, 0);
const near = watches.findLast((watch) => watch.seen.size === 3);
near.tell([{ target: [...near.seen][0], isIntersecting: true }]);
assert.equal(stage().all((one) => one.attributes.class === 'code-word').length, 200);
assert.doesNotMatch(stage().text, /\u202e/);
await press('Edit');
assert.match(sheet().text, /The file has hidden signs\. The new file does not have them\./);

// A table: the arrow keys choose a cell, and Enter writes in it.
await open(2);
const grid = stage();
context.document.activeElement = grid;
assert.ok(key('ArrowDown'));
assert.match(sheet().text, /Row 2, “Name”Coffee/);
assert.ok(key('ArrowRight'));
assert.match(sheet().text, /Row 2, “Price”3/);
await press('Edit');
context.document.activeElement = stage();
assert.ok(key('ArrowDown'));
const cell = () => sheet().all((one) => one.attributes.id === 'cell-text')[0];
assert.equal(cell().value, '');
cell().oninput({ target: { value: '2' } });
cell().oninput({ target: { value: '2,5' } });
await press('Add a row');
await press('Add a column');
await press('Undo');
await press('Undo');
await press('Attach to answer');
assert.deepEqual(await last(), ['p changed.csv', 'Name,Price\nCoffee,3\nTea,"2,5"\n', 'text/csv']);
await open(2);
await press('Edit');
await press('Remove the row');
await press('Remove the column');
await press('Attach to answer');
assert.deepEqual(await last(), ['p changed.csv', 'Price\n""\n'.replace('""', ''), 'text/csv']);
context.document.activeElement = body;

// Only the pages that are near are asked for, two at a time.
for (let page = 1; page <= 14; page += 1) answers.set(`view/${hex(4)}/page/${page}`, [200, 'page']);
await open(3);
assert.match(sheet().text, /PDF, 100 B, 14 pages.*1 of 14/s);
const pages = watches.findLast((watch) => watch.seen.size === 14);
const before = asked.length;
pages.tell([...pages.seen].slice(0, 3).map((target) => ({ target, isIntersecting: true })));
assert.equal(asked.length - before, 2);
await settle();
assert.equal(asked.length - before, 3);
assert.match(asked.at(-1), /page\/3\?width=\d+$/);
await press('Edit');
assert.equal(stage().attributes.role, 'application');

// The ends of the lines stay as they were.
await open(4);
await press('Edit');
write('a\nb\nc\n');
await press('Attach to answer');
assert.deepEqual(await last(), ['b changed.txt', 'a\r\nb\r\nc\r\n', 'text/plain']);

// What is wrong, and what to do.
assert.match((await open(5)).text, /this file has a password \[view\.protected\].*Fix: save it.*Try again/s);
assert.match((await open(7)).text, /murmur cannot show this kind of file\. Save it, and open it in another program\./);
assert.match((await open(10)).text, /This file is empty\./);
const many = asked.length;
assert.match((await open(9)).text, /this file is too large to show/);
assert.equal(asked.length, many);
// A sound is never asked for as a whole, and a drawing with code in it is a text.
await open(8);
assert.equal(asked.length, many);
assert.equal(stage().all((one) => one.tag === 'audio')[0].src, `/api/media/${hex(9)}`);
assert.match((await open(11)).text, /Code, xml/);

// Marks on a picture, with the keys alone.
await open(6);
assert.match(sheet().text, /Picture, 100 B, 400 × 200/);
await press('Edit');
context.document.activeElement = stage();
for (const one of ['Enter', 'ArrowRight', 'ArrowDown', 'Enter']) assert.ok(key(one));
await press('Turn');
await press('Attach to answer');
assert.deepEqual(await last(), ['photo changed.jpg', '200x400', 'image/jpeg']);
context.document.activeElement = body;

// The arrows go to the other files, around the end. Escape closes.
await open(11);
assert.ok(key('ArrowRight'));
await settle();
assert.match(sheet().text, /File 1 of 12/);
assert.ok(key('ArrowLeft'));
await settle();
assert.match(sheet().text, /File 12 of 12/);
assert.ok(key('Escape'));
assert.equal(run('state.overlay'), null);

// One that is not sent yet waits until the computer has it. A picture does not.
const file = new File(['a,b'], 'new.csv', { type: 'text/csv' });
context.files = [{ file, name: 'new.csv', size: 3, id: null, share: 0.4, failure: null }, { file: new File(['x'], 'p.png', { type: 'image/png' }), name: 'p.png', size: 1, id: null, share: 0, failure: null }];
assert.match((await open(0)).text, /The file goes to your computer first: 40%/);
answers.set('view/upload/abc', [200, { name: 'new.csv', size: 3, cut: false, exact: true, kind: 'table', separator: ',', rows: [['a', 'b']] }]);
context.files[0].id = 'abc';
sheet();
await settle();
assert.match(sheet().text, /Table, 3 B, 1 row/);
assert.match((await open(1)).text, /Picture, 1 B, 400 × 200/);
assert.equal(buttons('Save').length, 0);

console.log('files are shown, searched and changed');
process.exit(0);
