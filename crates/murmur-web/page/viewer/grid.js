// A table of any size: only the cells that can be seen are on the page. The first row has
// the names of the columns and stays at the top, and the numbers stay at the left.

const NARROWEST = 64;
const WIDEST_CELL = 320;
const NUMBER_WIDTH = 52;
// Rows that decide how wide a column is.
const MEASURED = 300;

const rowHeight = () => Math.round((isTouch.matches ? 44 : 34) * textScale());

function gridOf(first, chosen) {
  let rows = first;
  let lefts = [0];
  let at = null;
  let hits = new Set();
  const sheet = h('div', { class: 'grid-sheet' });
  const element = h('div', { key: stageKey(), class: 'viewer-stage of-table', tabindex: 0, role: 'grid', 'aria-label': 'Table. The arrow keys choose a cell', 'data-kept': true }, sheet);
  const columns = () => lefts.length - 1;

  const measure = () => {
    const count = rows.reduce((most, row) => Math.max(most, row.length), 1);
    const letters = new Array(count).fill(0);
    for (const row of rows.slice(0, MEASURED)) row.forEach((cell, column) => { letters[column] = Math.max(letters[column], Math.min(cell.length, 60)); });
    lefts = [0];
    for (const many of letters) lefts.push(lefts.at(-1) + Math.round(Math.min(Math.max(many * 9 * textScale() + 30, NARROWEST), WIDEST_CELL)));
  };
  const cell = (row, column) => {
    const isChosen = at && at[0] === row && at[1] === column;
    return h('div', {
      key: `cell ${column}`, id: isChosen ? 'chosen-cell' : null, role: row ? 'gridcell' : 'columnheader', 'aria-colindex': column + 1, 'aria-selected': String(Boolean(isChosen)),
      class: `grid-cell cut ${isChosen ? 'chosen' : ''} ${hits.has(`${row} ${column}`) ? 'hit' : ''}`,
      css: { left: `${NUMBER_WIDTH + lefts[column]}px`, width: `${lefts[column + 1] - lefts[column]}px` }, onclick: () => choose(row, column),
    }, oneLine(rows[row][column] ?? '', 120));
  };
  const line = (row, from, until, top) => h('div', { key: `row ${row}`, role: 'row', 'aria-rowindex': row + 1, class: row ? 'grid-row' : 'grid-row grid-head', css: { top: `${top}px` } },
    h('div', { key: 'number', class: 'grid-number', 'aria-hidden': 'true' }, String(row + 1)), Array.from({ length: until - from }, (_, index) => cell(row, from + index)));
  const paint = () => {
    const height = rowHeight();
    const { scrollTop: top, scrollLeft: left, clientHeight: tall = 600, clientWidth: wide = 900 } = element;
    const until = lefts.findIndex((place) => place > left + wide);
    const last = until < 0 ? columns() : Math.min(until, columns());
    const from = Math.max(Math.min(lefts.findLastIndex((place) => place <= left), columns() - 1), 0);
    const start = Math.max(Math.floor(top / height) - 4, 1);
    const end = Math.min(Math.ceil((top + tall) / height) + 4, rows.length);
    sheet.style.setProperty('height', `${rows.length * height}px`);
    sheet.style.setProperty('width', `${NUMBER_WIDTH + lefts.at(-1)}px`);
    element.setAttribute('aria-rowcount', rows.length);
    element.setAttribute('aria-colcount', columns());
    if (at) element.setAttribute('aria-activedescendant', 'chosen-cell');
    show(sheet, rows.length > 0 && line(0, from, last, 0), Array.from({ length: Math.max(end - start, 0) }, (_, index) => line(start + index, from, last, (start + index) * height)));
  };
  const reveal = ([row, column]) => {
    const height = rowHeight();
    if (row) element.scrollTop = Math.min(Math.max(element.scrollTop, (row + 1) * height - element.clientHeight), (row - 1) * height);
    element.scrollLeft = Math.min(Math.max(element.scrollLeft, NUMBER_WIDTH + lefts[column + 1] - element.clientWidth), lefts[column]);
  };
  function choose(row, column) {
    at = rows.length ? [Math.min(Math.max(row, 0), rows.length - 1), Math.min(Math.max(column, 0), columns() - 1)] : null;
    if (at) reveal(at);
    paint();
    chosen(at);
  }

  let isAwaited = false;
  const later = () => {
    if (isAwaited) return;
    isAwaited = true;
    requestAnimationFrame(() => { isAwaited = false; paint(); });
  };
  element.addEventListener('scroll', later, { passive: true });
  const watch = new ResizeObserver(later);
  watch.observe(element);
  measure();
  paint();
  return {
    element, choose,
    chosen: () => at,
    columns,
    set(next) {
      rows = next;
      measure();
      if (at) choose(...at);
      else paint();
    },
    // Returns whether the key was for the table.
    key(event) {
      const page = Math.max(Math.floor(element.clientHeight / rowHeight()) - 2, 1);
      const by = { ArrowDown: [1, 0], ArrowUp: [-1, 0], ArrowRight: [0, 1], ArrowLeft: [0, -1], PageDown: [page, 0], PageUp: [-page, 0], Home: [0, -columns()], End: [0, columns()] }[event.key];
      if (!by || document.activeElement !== element || !isPlain(event)) return false;
      if (at) choose(at[0] + by[0], at[1] + by[1]);
      else choose(Math.min(1, rows.length - 1), 0);
      return true;
    },
    mark(found) {
      hits = new Set(found.map(([row, column]) => `${row} ${column}`));
      paint();
    },
    end: () => watch.disconnect(),
  };
}

const nameOfCell = (rows, [row, column]) => `Row ${row + 1}, ${row && oneLine((rows[0] || [])[column] || '', 30) ? `“${oneLine(rows[0][column], 30)}”` : `column ${column + 1}`}`;

function tableContent(seen, file) {
  const { rows } = seen;
  if (!rows.length) return { element: stageOf('of-none', 'Table', note('This table has no rows.')), end() {}, edit: seen.exact && (async () => tableEditor(seen, file)) };
  const grid = gridOf(rows, draw);
  let hits = [];
  return {
    element: grid.element, key: grid.key, end: grid.end,
    edit: seen.exact && (async () => tableEditor(seen, file, grid.chosen())),
    // A cell shows its start. All of it is here.
    bar: () => {
      const at = grid.chosen();
      const text = at && (rows[at[0]][at[1]] ?? '');
      return at && h('div', { key: 'cell', class: 'viewer-cell' }, faint(nameOfCell(rows, at)), h('p', { class: 'text', tabindex: 0 }, text || '(empty)'));
    },
    find(words) {
      const wanted = words.toLowerCase();
      hits = [];
      for (let row = 0; wanted && row < rows.length; row += 1) rows[row].forEach((cell, column) => { if (hits.length < MOST_HITS && cell.toLowerCase().includes(wanted)) hits.push([row, column]); });
      grid.mark(hits);
      return hits.length;
    },
    goToHit: (number) => grid.choose(...hits[number]),
  };
}
