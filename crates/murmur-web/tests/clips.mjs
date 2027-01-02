// The parts of what was copied last: what they are called, and how they are taken out.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const source = fs.readFileSync('page/chat/clipboard.js', 'utf8');
const acts = [];
const h = (tag, props, ...children) => ({ tag, props, children });
const view = (kind) => (...given) => ({ kind, given });
const context = {
  acts, h, CARD_TEXTS: {}, COMMAND: 'Ctrl', line: (...inside) => inside, block: (_, ...inside) => inside,
  plural: (count, one, many) => `${count} ${count === 1 ? one : many}`,
  oneLine: (text, most) => text.slice(0, most),
  excerpt: (text) => [text, false],
  faint: view('faint'), note: view('note'), icon: view('icon'), fileView: view('file'),
  button: (name, go) => ({ name, go }), iconButton: (_, name, go) => ({ name, go }),
  act: (action) => acts.push(action), blocked: () => null, exact: () => 'now',
  clips: { found: [] }, sorted: { clips: [] }, openFiles() {}, loadWhole() {},
};
const run = (code) => vm.runInContext(code, context);
vm.createContext(context);
run(source);

const text = { name: 'cargo test.txt', media_type: 'text/x-murmur-clip', size: 9, hash: [1] };
const file = { name: 'plan.txt', media_type: 'text/plain', size: 9, hash: [2] };
const clip = (files) => ({ key: 'a', machine: 'laptop', timestamp: { millis: 1 }, event: { clip_files: files } });
const summary = (files) => {
  context.item = clip(files);
  return run('clipSummary(item)');
};
assert.equal(summary([text, text, file]), '2 texts and 1 file: cargo test');
assert.equal(summary([text]), 'cargo test');
assert.equal(summary([file, file]), 'plan.txt and 1 more');
assert.equal(summary([]), '(cleared)');

// Every button in what is shown, by its name.
const buttons = (shown) => [shown].flat(Infinity).filter(Boolean).flatMap((one) => (one.go ? [one] : buttons([...(one.children || []), ...(one.given || [])])));
context.item = clip([text, file]);
assert.deepEqual(buttons(run('clipPreview(item)')), []);
context.sorted.clips = [{ other_human: 'bo' }, context.item];
const shown = buttons(run('clipPreview(item)'));
assert.deepEqual(shown.map((one) => one.name), ['Clear', 'Remove cargo test', 'Remove plan.txt']);
for (const one of shown) one.go();
assert.deepEqual(acts.map((act) => act.body.ask), ['clear', 'remove', 'remove']);
assert.deepEqual([...acts[1].body.hash], [1]);
const done = context.CARD_TEXTS.uncopy[1];
assert.deepEqual([done(acts[0]), done(acts[1])], ['The shared clipboard is empty', 'Removed cargo test']);

// The same again is one line, with the newest time. Another machine or contents is its own.
const at = (key, machine, event, more) => ({ key, machine, event, timestamp: { millis: 1 }, ...more });
Object.assign(context, { log: { version: 1 }, contains: () => true });
context.sorted.clips = [
  at('g', 'desk', { clip_files: [file] }), at('f', 'desk', { clip_files: [file] }), at('e', 'laptop', { clip_files: [file] }),
  at('d', 'laptop', { clip_text: 'start' }, { cut: true, mark: '1' }), at('c', 'laptop', { clip_text: 'start' }, { cut: true, mark: '2' }),
  at('b', 'laptop', { clip_text: 'start of all' }, { mark: '2' }), at('a', 'desk', { clip_files: [file] }),
];
context.clips = { query: '', found: [], selected: 'f' };
assert.equal(run('findClips().map((item) => item.key).join()'), 'g,e,d,c,a');
assert.equal(context.clips.selected, 'g');
