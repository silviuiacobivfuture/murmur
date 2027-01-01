// Changes a text or a table. What is made is always a new file.

// Letters that come faster than this are one step for Undo.
const ONE_STEP = 900;
// All steps together, in letters, so that a large text does not fill the memory.
const MOST_KEPT = 4e7;

const newFile = (text, name, type) => new File([text], name, { type });
// The ends of the lines stay as they were.
const withEnds = (text, before) => (before.includes('\r\n') ? text.replace(/\r?\n/g, '\r\n') : text);

function textEditor(source, kind, file) {
  const first = clean(source);
  const hides = first !== source.replaceAll('\r', '');
  const steps = stepsOf(first, Math.max(Math.floor(MOST_KEPT / (first.length + 1000)), 5));
  let last = 0;
  const field = h('textarea', {
    key: stageKey(), class: `viewer-stage viewer-write ${kind === 'code' ? 'is-code' : ''}`, 'aria-label': 'The text', 'data-kept': true, spellcheck: kind === 'code' ? 'false' : 'true', autocapitalize: 'none',
    oninput: () => {
      steps.set(field.value, Date.now() - last < ONE_STEP);
      last = Date.now();
      draw();
    },
  });
  field.value = first;
  const step = (by) => {
    if (!by()) return;
    last = 0;
    field.value = steps.now();
    draw();
  };
  const editor = {
    element: field,
    isChanged: () => steps.now() !== first,
    canUndo: steps.canUndo,
    undo: () => step(steps.undo),
    redo: () => step(steps.redo),
    // Signs that nobody sees can mislead, and the new file is without them.
    bar: () => hides && note('The file has hidden signs. The new file does not have them.'),
    make: async () => newFile(withEnds(steps.now(), source), changedName(file.name), typeOf(file) || 'text/plain'),
    end() { editor.stopSeeing(); },
    stopSeeing() {
      if (editor.element === field) return;
      editor.seen.end();
      Object.assign(editor, { element: field, seen: null });
    },
  };
  if (kind === 'markdown') {
    editor.preview = () => {
      if (editor.element !== field) editor.stopSeeing();
      else {
        editor.seen = formattedContent(steps.now());
        editor.element = editor.seen.element;
      }
      draw();
    };
    editor.isSeen = () => editor.element !== field;
  }
  return editor;
}

// The same rules as `write_table` in the crate murmur-view.
const writeRows = (separator, rows) => rows.map((row) => `${row.map((cell) => (cell.includes(separator) || /["\r\n]/.test(cell) ? `"${cell.replaceAll('"', '""')}"` : cell)).join(separator)}\n`).join('');

const without = (list, place) => list.filter((_, index) => index !== place);
const wider = (row, column) => [...row, ...new Array(Math.max(column + 1 - row.length, 0)).fill('')];

function tableEditor({ rows: first, separator }, file, start = null) {
  const steps = stepsOf(first);
  // The cell that is written in now. All its letters are one step.
  let writes = null;
  const grid = gridOf(first, () => {
    writes = null;
    draw();
  });
  const put = (rows, joins = false) => {
    steps.set(rows, joins);
    grid.set(rows);
    draw();
  };
  const write = (text) => {
    const [row, column] = grid.chosen();
    const at = `${row} ${column}`;
    const joins = writes === at;
    const rows = steps.now().slice();
    rows[row] = wider(rows[row], column);
    rows[row][column] = text;
    put(rows, joins);
    writes = at;
  };
  const step = (by) => {
    if (!by()) return;
    grid.set(steps.now());
    writes = null;
    draw();
  };
  const addRow = () => {
    const [row] = grid.chosen() || [steps.now().length - 1];
    put(steps.now().toSpliced(row + 1, 0, new Array(Math.max(grid.columns(), 1)).fill('')));
    grid.choose(row + 1, (grid.chosen() || [0, 0])[1]);
  };
  const addColumn = () => {
    const column = (grid.chosen() || [0, grid.columns() - 1])[1];
    put(steps.now().map((row) => wider(row, column).toSpliced(column + 1, 0, '')));
    grid.choose((grid.chosen() || [0])[0], column + 1);
  };
  const none = () => (grid.chosen() ? null : 'Choose a cell first');
  if (start) grid.choose(...start);
  else if (first.length) grid.choose(Math.min(1, first.length - 1), 0);
  return {
    element: grid.element,
    isChanged: steps.isChanged, canUndo: steps.canUndo,
    undo: () => step(steps.undo),
    redo: () => step(steps.redo),
    key(event) {
      const isField = document.activeElement.id === 'cell-text';
      if (event.key === 'Enter' && isField && !event.shiftKey && !event.isComposing) {
        grid.choose(grid.chosen()[0] + 1, grid.chosen()[1]);
        grid.element.focus({ preventScroll: true });
        return true;
      }
      if (event.key === 'Enter' && document.activeElement === grid.element && grid.chosen()) {
        wantFocus('cell-text');
        return true;
      }
      return grid.key(event);
    },
    bar: () => {
      const at = grid.chosen();
      const rows = steps.now();
      const words = { small: true };
      return [
        at && h('label', { key: 'cell', class: 'viewer-cell' }, faint(nameOfCell(rows, at)),
          h('textarea', { id: 'cell-text', class: 'written', rows: 1, 'aria-label': 'The text of the cell', value: rows[at[0]][at[1]] ?? '', oninput: (event) => write(event.target.value) })),
        h('div', { key: 'rows', class: 'viewer-tools' },
          button('Add a row', addRow, words), button('Remove the row', () => put(without(rows, at[0])), { ...words, blocked: none() }),
          button('Add a column', addColumn, words), button('Remove the column', () => put(rows.map((row) => without(row, at[1]))), { ...words, blocked: none() || (grid.columns() < 2 && 'This is the only column') })),
      ];
    },
    make: async () => newFile(writeRows(separator, steps.now()), changedName(file.name), typeOf(file) || 'text/csv'),
    end: grid.end,
  };
}
