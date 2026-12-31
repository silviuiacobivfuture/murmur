// The page must never stay blank: its first bytes say that it loads, and a script
// that every browser can run says why it did not start.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

const html = fs.readFileSync('page/index.html', 'utf8');
const script = fs.readFileSync('page/first.js', 'utf8');

function page() {
  const parts = { early: { textContent: 'murmur is loading.' }, late: { className: 'early late' } };
  const listeners = [];
  const window = { addEventListener: (kind, run, early) => listeners.push({ kind, run, early }) };
  vm.runInNewContext(script, { window, document: { getElementById: (id) => parts[id] || null } });
  const [{ kind, run, early }] = listeners;
  assert.deepEqual([kind, early], ['error', true], 'also for a file that did not load');
  return { parts, fail: run };
}

test('the first bytes say that the page loads, before any script', () => {
  const said = html.indexOf('murmur is loading.');
  assert.ok(said > 0 && said < 2000, 'in the first packet');
  assert.match(html, /<p id="late" class="early late">Load the page again\. If that does not help, update this browser/);
  // The guard comes before the page's own script and does not wait for it.
  const first = html.indexOf('<script src="/first.js');
  assert.ok(first > 0 && first < html.indexOf('<script src="/page.js'));
  assert.doesNotMatch(html.slice(first, html.indexOf('>', first)), /defer|async|module/);
  const style = fs.readFileSync('page/style/shell.css', 'utf8');
  assert.match(style, /\.late \{ visibility: hidden; animation: late 0s 8s forwards; \}/, 'shown without any script');
});

test('a browser too old for the page can still run the guard', () => {
  const code = script.replace(/\/\/.*$/gm, '');
  assert.doesNotMatch(code, /=>|\bconst\b|\blet\b|`|\?\.|\?\?|\.\.\.|\bclass\b|\basync\b/);
  assert.ok(script.length < 1200);
});

test('a fault in the script is told in place of a blank page', () => {
  const { parts, fail } = page();
  fail({ message: "SyntaxError: Unexpected token '?'", target: {} });
  assert.equal(parts.early.textContent, "murmur did not start in this browser: SyntaxError: Unexpected token '?'.");
  assert.equal(parts.late.className, 'early', 'what to do is shown at once');
});

test('a part that did not arrive is told', () => {
  const { parts, fail } = page();
  fail({ target: { src: 'http://100.64.0.1:47801/page.js?v=1' } });
  assert.equal(parts.early.textContent, 'murmur did not start in this browser: a part of it did not arrive.');
});

test('a page that has drawn itself is left alone', () => {
  const { parts, fail } = page();
  delete parts.early;
  fail({ message: 'later fault', target: {} });
  assert.equal(parts.late.className, 'early late');
});
