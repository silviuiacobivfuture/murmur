// Runs the cases of murmur-core through the page's own function for names.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const context = vm.createContext({});
vm.runInContext(fs.readFileSync('page/naming.js', 'utf8'), context);
const check = vm.runInContext('checkName', context);
const hint = vm.runInContext('nameHint', context);

const lines = fs.readFileSync('../murmur-core/tests/names.txt', 'utf8').split('\n').filter((line) => line.trim());
assert.ok(lines.length > 40, `${lines.length} cases`);
for (const line of lines) {
  // Projects give groups their names now, so nobody types one.
  if (line.startsWith('{"what":"team"')) continue;
  const { what, typed, code = null, name, says = null, ...known } = JSON.parse(line);
  const found = check(what, typed, known);
  assert.deepEqual(
    [found.code ?? null, found.code ? found.free : found.name, found.says ?? null], [code, name, says], line,
  );
  if (found.free) assert.equal(check(what, found.free, known).name, found.free, `the proposal is refused: ${line}`);
}
assert.equal(hint('agent', 'api'), null);
assert.equal(hint('agent', 'api', { taken: ['api'] }), 'Another agent is already called api. api-2 is free');
