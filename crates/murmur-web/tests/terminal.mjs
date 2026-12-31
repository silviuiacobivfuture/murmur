// What a terminal of the page makes of the text of programs. Run with `node --test`.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const read = (name) => readFileSync(new URL(`../page/terminal/${name}.js`, import.meta.url), 'utf8');
const made = vm.runInNewContext(`${read('letters')}${read('screen')}${read('keys')};({ Screen, keyText, pasted, PLAIN, widthOf })`);
const { Screen, keyText, pasted } = made;

const after = (text, columns = 10, rows = 4) => {
  const said = [];
  const screen = new Screen(columns, rows, (answer) => said.push(answer));
  screen.write(text);
  return Object.assign(screen, { said });
};

test('lines wrap, scroll and stay in the past', () => {
  assert.equal(after('abc\r\ndef').text(), 'abc\ndef');
  const wrapped = after('0123456789ab');
  assert.equal(wrapped.text(), '0123456789\nab');
  // The cursor waits at the edge, so a full line and a line break are one break.
  assert.equal(after('0123456789\r\nab').text(), '0123456789\nab');
  const long = after('1\r\n2\r\n3\r\n4\r\n5\r\n6');
  assert.equal(long.text(), '3\n4\n5\n6');
  assert.deepEqual(Array.from(long.past, (line) => long.textOf(line)), ['1', '2']);
});

test('the cursor, clearing, inserting and deleting', () => {
  assert.equal(after('abcdef\x1b[3D\x1b[K').text(), 'abc');
  assert.equal(after('abcdef\x1b[1;2H\x1b[2P').text(), 'adef');
  assert.equal(after('abcdef\x1b[1;2H\x1b[2@').text(), 'a  bcdef');
  assert.equal(after('abcdef\x1b[1;2H\x1b[2X').text(), 'a  def');
  assert.equal(after('a\r\nb\r\nc\x1b[2;1H\x1b[L').text(), 'a\n\nb\nc');
  assert.equal(after('a\r\nb\r\nc\x1b[1;1H\x1b[M').text(), 'b\nc');
  assert.equal(after('a\r\nb\x1b[2J\x1b[Hc').text(), 'c');
  assert.equal(after('a\r\nb\r\nc\x1b[2;2H\x1b[1J').text(), '\n\nc');
  assert.equal(after('x\x1b[3b').text(), 'xxxx');
});

test('a region scrolls alone, and goes back', () => {
  const region = after('1\r\n2\r\n3\r\n4\x1b[2;3r\x1b[3;1H\nnew');
  assert.equal(region.text(), '1\n3\nnew\n4');
  assert.equal(region.past.length, 0);
  assert.equal(after('1\r\n2\r\n3\r\n4\x1b[2;3r\x1b[2;1H\x1bMnew').text(), '1\nnew\n2\n4');
});

test('the second screen gives the first one back', () => {
  const screen = after('shell\x1b[?1049h\x1b[Hvim\x1b[?1h\x1b[?2004h');
  assert.equal(screen.text(), 'vim');
  assert.ok(screen.modes.arrows && screen.modes.pastes);
  screen.write('\x1b[?1049l$');
  assert.equal(screen.text(), 'shell$');
});

test('colours of all three kinds, and nothing that is not known', () => {
  const looks = (text) => after(text, 20).lines[0].cells.filter((cell) => cell.text === 'x').map(({ look }) => JSON.parse(JSON.stringify(look)));
  const [red, bright, cube, exact, plain] = looks('\x1b[1;31mx\x1b[0;92mx\x1b[38;5;208mx\x1b[48;2;1;2;3mx\x1b[mx');
  assert.ok(red.fg === 1 && red.bold);
  assert.ok(bright.fg === 10 && !bright.bold);
  assert.equal(cube.fg, 'rgb(255,135,0)');
  assert.deepEqual([exact.fg, exact.bg], ['rgb(255,135,0)', 'rgb(1,2,3)']);
  assert.deepEqual(plain, JSON.parse(JSON.stringify(made.PLAIN)));
  assert.equal(looks('\x1b[38:5:9mx')[0].fg, 9);
});

test('titles, links and the clipboard go nowhere, also in parts', () => {
  assert.equal(after('a\x1b]0;title\x07b\x1b]52;c;c2VjcmV0\x1b\\c\x1b]8;;http://x\x1b\\d\x1bPq#1\x1b\\e').text(), 'abcde');
  const screen = after('a\x1b[3');
  screen.write('1mb\x1b]0;ti');
  screen.write('tle\x07c');
  assert.equal(screen.text(), 'abc');
  assert.equal(screen.lines[0].cells[1].look.fg, 1);
});

test('wide letters, accents and boxes keep their places', () => {
  assert.equal(after('漢字x').cursor.column, 5);
  assert.equal(after('123456789漢').text(), '123456789\n漢');
  assert.equal(after('e\u0301x').lines[0].cells[0].text, 'e\u0301');
  assert.equal(after('漢\x1b[1;2Hx').text(), ' x');
  assert.equal(after('\x1b(0lqk\x1b(Bq').text(), '┌─┐q');
});

test('it answers only what programs may ask', () => {
  assert.deepEqual(after('ab\x1b[6n\x1b[c\x1b[5n').said, ['\x1b[1;3R', '\x1b[?62;22c', '\x1b[0n']);
  // Those that would put its own text into the input.
  assert.deepEqual(after('\x1b[21t\x1b]10;?\x07\x1bP+q544e\x1b\\\x05').said, []);
});

test('another size keeps what is at the cursor', () => {
  const screen = after('1\r\n2\r\n3\r\n4');
  screen.resize(5, 2);
  assert.equal(screen.text(), '3\n4');
  assert.equal(screen.cursor.row, 1);
  assert.equal(screen.past.length, 2);
  screen.resize(12, 5);
  screen.write('567890');
  assert.equal(screen.text(), '3\n4567890');
  const short = after('$');
  short.resize(10, 2);
  assert.equal(short.past.length, 0);
});

test('any bytes at all leave it as large as it was', () => {
  let seed = 7;
  const next = (to) => { seed = (seed * 48271) % 2147483647; return seed % to; };
  const parts = ['\x1b[', '\x1b', ';', '?', '1049h', '1049l', 'r', 'H', 'L', 'M', 'P', '@', 'J', 'K', 'S', 'T', 'X', 'b', '漢', '\u0301', 'a', '\n', '\t', '\b', '9', '99999', '2', '0', '3', 'm', '\x1bM', '\x1b7', '\x1b8', '\x1b[4h'];
  const screen = after('');
  for (let round = 0; round < 40000; round += 1) {
    screen.write(parts[next(parts.length)]);
    if (round % 500 === 0) screen.resize(2 + next(30), 1 + next(12));
    const { row, column } = screen.cursor;
    assert.ok(screen.lines.length === screen.rows && row >= 0 && row < screen.rows && column >= 0 && column < screen.columns, `round ${round}`);
    if (round % 97 === 0) for (const line of screen.lines) assert.ok(line.cells.length === screen.columns && line.cells.every(Boolean), `round ${round}`);
  }
  assert.ok(screen.past.length <= 2000);
});

test('keys', () => {
  const key = (name, held = {}) => keyText({ key: name, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...held });
  assert.equal(key('c', { ctrlKey: true }), '\x03');
  assert.equal(key('b', { altKey: true }), '\x1bb');
  assert.equal(key('@', { ctrlKey: true, altKey: true }), '@');
  assert.equal(key('ArrowUp'), '\x1b[A');
  assert.equal(keyText({ key: 'ArrowUp' }, true), '\x1bOA');
  assert.equal(key('ArrowLeft', { ctrlKey: true }), '\x1b[1;5D');
  assert.equal(key('Delete'), '\x1b[3~');
  assert.equal(key('Tab', { shiftKey: true }), '\x1b[Z');
  assert.equal(key('Shift'), null);
  assert.equal(key('v', { metaKey: true }), null);
  // The end mark in what is pasted would let the rest run.
  assert.equal(pasted('a\nb\x1b[201~c', true), '\x1b[200~a\rb[201~c\x1b[201~');
});
