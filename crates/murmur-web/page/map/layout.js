// Where each agent of the map is, and the ways between them. The window has the same
// numbers in `map/layout.rs`. Every column has free space at its left and every row above
// it, and the lines stay in there. So a line never goes through a name.

const GUTTER = 30;
const CELL_LEAST = 214;
const CELL_MOST = 360;
const CELL_HEIGHT = 52;
const ROW_GAP = 20;
const HEAD_HEIGHT = 48;
const HEAD_GAP = 14;

// Each group is { id, cells: [key] }, with a machine for its head. Machines stand beside
// each other as long as there is room. With one column it is a list, and the lines are at
// its left.
function placeMap(groups, width, scale) {
  const fits = Math.floor(width / (CELL_LEAST * scale + GUTTER));
  const columns = Math.max(1, fits);
  const isList = columns === 1;
  const wide = isList ? width : Math.min(width / columns, CELL_MOST * scale);
  const height = CELL_HEIGHT * scale;
  const gap = isList ? 4 : ROW_GAP;
  const top = HEAD_HEIGHT * scale + (isList ? 0 : HEAD_GAP);
  const cells = new Map();
  const heads = [];
  let band = { y: 0, used: 0, rows: 0 };
  for (const { id, cells: all } of groups) {
    const span = Math.min(Math.max(all.length, 1), columns);
    if (band.used && band.used + span > columns) band = { y: band.y + top + band.rows * (height + gap) + 12, used: 0, rows: 0 };
    const first = band.used;
    heads.push({ id, x: first * wide + GUTTER, y: band.y, w: (all.length ? 1 : span) * wide - GUTTER, h: HEAD_HEIGHT * scale });
    all.forEach((key, index) => cells.set(key, {
      x: (first + (index % span)) * wide + GUTTER, y: band.y + top + Math.floor(index / span) * (height + gap), w: wide - GUTTER, h: height,
    }));
    band.used += span;
    band.rows = Math.max(band.rows, Math.ceil(all.length / span));
  }
  return { cells, heads, isList, height: band.y + top + band.rows * (height + gap) };
}

// The corners from one agent to another: to the free space at the left, along it to the
// free space above the other one's row, and there across. `lane` keeps lines apart.
function wayBetween(from, to, lane) {
  const side = (cell) => cell.x - 7 - (lane % 4) * 5;
  const [start, end] = [from.y + from.h / 2, to.y + to.h / 2];
  if (Math.abs(from.x - to.x) < 1) return [[from.x - 2, start], [side(from), start], [side(from), end], [to.x - 3, end]];
  const above = to.y - 4 - (lane % 3) * 5;
  return [[from.x - 2, start], [side(from), start], [side(from), above], [side(to), above], [side(to), end], [to.x - 3, end]];
}

// The same as a path with round corners.
function pathOf(corners) {
  const parts = [`M${corners[0].join(' ')}`];
  for (let i = 1; i < corners.length - 1; i += 1) {
    const [before, corner, after] = [corners[i - 1], corners[i], corners[i + 1]];
    const reach = (one) => Math.abs(one[0] - corner[0]) + Math.abs(one[1] - corner[1]);
    const round = Math.min(7, reach(before) / 2, reach(after) / 2);
    const towards = (one) => {
      const far = reach(one) || 1;
      return [corner[0] + ((one[0] - corner[0]) / far) * round, corner[1] + ((one[1] - corner[1]) / far) * round];
    };
    parts.push(`L${towards(before).join(' ')}Q${corner.join(' ')} ${towards(after).join(' ')}`);
  }
  return `${parts.join('')}L${corners.at(-1).join(' ')}`;
}

// The nearest one in a direction, for the arrow keys.
function nextIn(cells, key, [right, down]) {
  const from = cells.get(key);
  if (!from) return null;
  let best = null;
  for (const [other, cell] of cells) {
    const along = (cell.x - from.x) * right + (cell.y - from.y) * down;
    const aside = Math.abs((cell.x - from.x) * down) + Math.abs((cell.y - from.y) * right);
    const far = along + aside * 3;
    if (along > 1 && (!best || far < best.far)) best = { other, far };
  }
  return best && best.other;
}
