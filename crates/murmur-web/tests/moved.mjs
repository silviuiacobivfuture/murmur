// What a machine did after an update, as the page words it: what waits is shown first and
// has its button, and a machine that was just installed says nothing.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const pressed = [];
const flat = (value) => (Array.isArray(value) ? value.flat(9).filter(Boolean) : [value].filter(Boolean));
const context = vm.createContext({
  h: (name, about, ...kids) => flat(kids).join('\n'), note: (words) => words, line: (...kids) => flat(kids).join('\n'),
  badge: (glyph, words, tone) => `${glyph} ${words} ${tone}`, clean: (words) => words, oneLine: (words, most) => String(words).slice(0, most),
  button: (words, run, { name = words, blocked }) => { pressed.push([name, run, blocked]); return `[${words}]`; },
  blocked: () => null, localAsk: (ask) => ({ request: 'local', ask }), setThere: (machine, change) => context.done.push([machine.name, change]),
  openOverlay: (what) => context.done.push(what), restartAgent: (machine, agent) => `restart ${agent}@${machine.name}`, done: [],
});
const run = (code) => vm.runInContext(code, context);
run(fs.readFileSync('page/machine/moved.js', 'utf8'));
const machine = (steps, before = '0.8.1') => ({ name: 'desk', online: true, facts: { moved: { version: '0.9.0', before, steps } } });
const of = (name, given) => { context.given = given; return run(`${name}(given)`); };

const done = { step: 'keys', state: 'done', said: 'murmur has new keys' };
const failed = { step: 'plugin', state: 'failed', said: 'The plugin is old', why: 'claude said no', fix: 'install it' };
const waits = { step: 'claudes', state: 'waits', said: '1 Claude is old', agents: ['api'] };

assert.equal(of('movedInShort', machine([done])), null);
assert.equal(of('movedInShort', machine([done, failed])), 'The plugin is old');
assert.equal(of('movedInShort', machine([failed, waits])), '2 things wait after the update');
assert.equal(of('movedOf', machine([done], null)), null, 'it was just installed');
assert.ok(of('movedOf', machine([waits], null)));
assert.equal(of('movedOf', { name: 'old', facts: { version: '0.8.1' } }) ?? null, null);

const shown = flat(of('movedPart', machine([done, failed, waits]))).join('\n');
for (const words of ['Updated from 0.8.1 to 0.9.0', 'Claude Code plugin bad', 'claude said no. What to do: install it', '[Restart api]']) assert.ok(shown.includes(words), `${words} in ${shown}`);
for (const [, press] of pressed) press();
assert.deepEqual(JSON.parse(JSON.stringify(context.done)), [['desk', { request: 'local', ask: 'repair' }], 'restart api@desk']);

// Each step has a name here, as in the program.
const steps = fs.readFileSync('../murmur-proto/src/moving.rs', 'utf8');
for (const [, name] of steps.split('pub fn title')[1].split('}')[0].matchAll(/=> "([^"]+)"/g)) assert.ok(run('Object.values(MOVED_TITLES)').includes(name), name);

console.log('ok');
