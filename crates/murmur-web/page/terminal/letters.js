// How a program in a terminal writes: colours, wide letters and the lines of boxes.

// What a cell looks like. One object for each look, so that two are the same if
// they are the same object.
const PLAIN = { fg: null, bg: null, bold: false, dim: false, italic: false, under: false, inverse: false, hidden: false, strike: false };
const looks = new Map();
function lookOf(wanted) {
  const key = Object.values(wanted).join();
  if (!looks.has(key)) {
    if (looks.size > 4000) looks.clear();
    looks.set(key, wanted);
  }
  return looks.get(key);
}
looks.set(Object.values(PLAIN).join(), PLAIN);

const STEPS_OF_CUBE = [0, 95, 135, 175, 215, 255];
// One of 256 colours: the first 16 are those of the page, as a number.
function colourOf(index) {
  if (index < 16) return index;
  if (index > 231) {
    const grey = 8 + (index - 232) * 10;
    return `rgb(${grey},${grey},${grey})`;
  }
  const at = index - 16;
  return `rgb(${[Math.floor(at / 36), Math.floor(at / 6) % 6, at % 6].map((step) => STEPS_OF_CUBE[step]).join()})`;
}

// "38;5;208" and "38;2;1;2;3", also with colons. Returns the colour and how many
// numbers belong to it.
function longColour(numbers, at) {
  const byte = (value) => Math.min(255, Math.max(0, value || 0));
  if (numbers[at + 1] === 5) return [colourOf(byte(numbers[at + 2])), 2];
  if (numbers[at + 1] === 2) return [`rgb(${numbers.slice(at + 2, at + 5).map(byte).join()})`, 4];
  return [null, 1];
}

const FLAGS = { 1: ['bold', true], 2: ['dim', true], 3: ['italic', true], 4: ['under', true], 7: ['inverse', true], 8: ['hidden', true], 9: ['strike', true],
  21: ['under', true], 23: ['italic', false], 24: ['under', false], 27: ['inverse', false], 28: ['hidden', false], 29: ['strike', false], 39: ['fg', null], 49: ['bg', null] };

// The look after "ESC [ ... m".
function nextLook(before, numbers) {
  let look = { ...before };
  const all = numbers.length ? numbers : [0];
  for (let at = 0; at < all.length; at += 1) {
    const number = all[at] || 0;
    if (number === 0) look = { ...PLAIN };
    else if (number === 22) Object.assign(look, { bold: false, dim: false });
    else if (FLAGS[number]) look[FLAGS[number][0]] = FLAGS[number][1];
    else if (number === 38 || number === 48) {
      const [colour, used] = longColour(all, at);
      look[number === 38 ? 'fg' : 'bg'] = colour;
      at += used;
    } else if (number >= 30 && number < 38) look.fg = number - 30;
    else if (number >= 40 && number < 48) look.bg = number - 40;
    else if (number >= 90 && number < 98) look.fg = number - 82;
    else if (number >= 100 && number < 108) look.bg = number - 92;
  }
  return lookOf(look);
}

// What takes two places, from the tables of Unicode, joined where that changes little.
const WIDE = [[0x1100, 0x115f], [0x231a, 0x231b], [0x23e9, 0x23ec], [0x23f0, 0x23f0], [0x23f3, 0x23f3], [0x25fd, 0x25fe], [0x2614, 0x2615], [0x2648, 0x2653], [0x267f, 0x267f],
  [0x2693, 0x2693], [0x26a1, 0x26a1], [0x26aa, 0x26ab], [0x26bd, 0x26be], [0x26c4, 0x26c5], [0x26ce, 0x26ce], [0x26d4, 0x26d4], [0x26ea, 0x26ea], [0x26f2, 0x26f3], [0x26f5, 0x26f5],
  [0x26fa, 0x26fa], [0x26fd, 0x26fd], [0x2705, 0x2705], [0x270a, 0x270b], [0x2728, 0x2728], [0x274c, 0x274c], [0x274e, 0x274e], [0x2753, 0x2755], [0x2757, 0x2757], [0x2795, 0x2797],
  [0x27b0, 0x27b0], [0x2b1b, 0x2b1c], [0x2b50, 0x2b50], [0x2b55, 0x2b55], [0x2e80, 0x303e], [0x3041, 0x33ff], [0x3400, 0x4dbf], [0x4e00, 0xa4cf], [0xa960, 0xa97c], [0xac00, 0xd7a3],
  [0xf900, 0xfaff], [0xfe30, 0xfe6f], [0xff00, 0xff60], [0xffe0, 0xffe6], [0x1f004, 0x1f004], [0x1f0cf, 0x1f0cf], [0x1f18e, 0x1f18e], [0x1f191, 0x1f19a], [0x1f200, 0x1f320],
  [0x1f32d, 0x1f335], [0x1f337, 0x1f37c], [0x1f37e, 0x1f393], [0x1f3a0, 0x1f3ca], [0x1f3cf, 0x1f3d3], [0x1f3e0, 0x1f3f0], [0x1f3f4, 0x1f3f4], [0x1f3f8, 0x1f43e], [0x1f440, 0x1f440],
  [0x1f442, 0x1f4fc], [0x1f4ff, 0x1f53d], [0x1f54b, 0x1f567], [0x1f57a, 0x1f57a], [0x1f595, 0x1f596], [0x1f5a4, 0x1f5a4], [0x1f5fb, 0x1f64f], [0x1f680, 0x1f6c5], [0x1f6cc, 0x1f6cc],
  [0x1f6d0, 0x1f6d7], [0x1f6dc, 0x1f6df], [0x1f6eb, 0x1f6ec], [0x1f6f4, 0x1f6fc], [0x1f7e0, 0x1f7eb], [0x1f90c, 0x1f93a], [0x1f93c, 0x1f945], [0x1f947, 0x1faff], [0x20000, 0x3fffd]];
const JOINS = /^[\p{Mn}\p{Me}\p{Cf}\u{1f3fb}-\u{1f3ff}]$/u;

function widthOf(letter) {
  const code = letter.codePointAt(0);
  if (code < 0x300) return code === 0xad ? 0 : 1;
  if (JOINS.test(letter)) return 0;
  let low = 0;
  let high = WIDE.length - 1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    if (code < WIDE[middle][0]) high = middle - 1;
    else if (code > WIDE[middle][1]) low = middle + 1;
    else return 2;
  }
  return 1;
}

// The letters that draw boxes, after "ESC ( 0".
const BOXES = Object.fromEntries([...'`afgjklmnopqrstuvwxyz{|}~'].map((from, at) => [from, [...'◆▒°±┘┐┌└┼⎺⎻─⎼⎽├┤┴┬│≤≥π≠£·'][at]]));
