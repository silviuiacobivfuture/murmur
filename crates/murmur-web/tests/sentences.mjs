// No sentence on a screen is longer than docs/STYLE.md allows, in the page and in the
// window. It reads the texts in the code, so it needs no screen that shows them.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const LIMIT = 25;
const PLACES = [
  ['page', '.js', /'((?:[^'\\\n]|\\.)*)'|`((?:[^`\\]|\\.)*)`|"((?:[^"\\\n]|\\.)*)"/gs],
  ['../murmur-window/src', '.rs', /"((?:[^"\\]|\\.)*)"/gs],
];

const long = (text) => text.split(/(?<=[.!?:])\s+/).filter((one) => one.split(/\s+/).length > LIMIT);
assert.equal(long('One two. Three four.').length, 0);
assert.equal(long(`Short. ${'word '.repeat(LIMIT)}end.`).length, 1);

for (const [folder, end, literal] of PLACES) {
  if (!fs.existsSync(folder)) continue;
  let read = 0;
  const found = [];
  for (const name of fs.readdirSync(folder, { recursive: true }).filter((one) => one.endsWith(end))) {
    // Without comments, whose quotes would look like the beginning of a text.
    const code = fs.readFileSync(path.join(folder, name), 'utf8').replace(/^\s*\/\/.*$/gm, '');
    for (const [, ...parts] of code.matchAll(literal)) {
      const text = parts.find((part) => part !== undefined)
        .replace(/\\\n\s*/g, '').replace(/\\n/g, '\n').replace(/\$?\{[^{}]*\}/g, 'X')
        // A command counts as one word.
        .replace(/`[^`\\]*\\?`/g, 'X').trim();
      // What begins or goes on like code is none.
      if (!/^[\p{L}\d“/]/u.test(text) || !/\p{L}{2,} \p{L}{2,}/u.test(text) || /[;=]\s*$|[{}<>]|=>/.test(text)) continue;
      if (/\w \w+ \w/.test(text)) read += 1;
      for (const one of long(text)) found.push(`${name}: ${one}`);
    }
  }
  assert.ok(read > 300, `only ${read} texts were read in ${folder}`);
  assert.deepEqual(found, []);
  console.log(`${read} texts in ${folder} have short sentences`);
}
