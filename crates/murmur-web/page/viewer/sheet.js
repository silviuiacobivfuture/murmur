// The viewer: one large sheet for all kinds of files, the same everywhere. What it shows
// is its `content`, and while a file is changed its `edit`. Each has an `element`, which
// fills the sheet, and says what it can do.

// `files` are the attachments of a message, or what was given to one. `more.attach` takes
// the changed file, `more.word` names that, and `more.whyNot` says why it cannot. With
// `more.isFixed` it can only be read.
function open(files, at = 0, more = {}) {
  OVERLAY_FOCUS.viewer ||= () => 'viewer-close';
  const overlay = {
    kind: 'viewer', look: 'viewer', files, at, more, under: state.overlay, view: viewerSheet, onkey: viewerKey, find: null, hits: 0, hit: 0,
    mayClose: () => mayLeave(overlay, closeOverlay), isChanged: () => Boolean(overlay.edit) && overlay.edit.isChanged(),
  };
  openOverlay(overlay);
  load(overlay);
}

function forget(overlay) {
  if (overlay.stop) overlay.stop.abort();
  if (overlay.edit) overlay.edit.end();
  if (overlay.content) overlay.content.end();
  Object.assign(overlay, { stop: null, edit: null, content: null, seen: null, failure: null, isAwaited: false, find: null, hits: 0, hit: 0, asks: null });
}

async function load(overlay) {
  const file = overlay.files[overlay.at];
  forget(overlay);
  // The computer can look into it once it has it.
  overlay.isAwaited = isGiven(file) && !file.id && !isLocal(file) && file.size > 0;
  const stop = new AbortController();
  overlay.stop = stop;
  draw();
  if (overlay.isAwaited) return;
  try {
    const seen = await readFile(file, stop.signal);
    if (stop.signal.aborted) {
      if (seen.picture) seen.picture.close();
      return;
    }
    Object.assign(overlay, { seen, content: contentOf(seen, file, overlay) });
  } catch (failure) {
    if (stop.signal.aborted) return;
    overlay.failure = asFailure(failure);
  }
  draw();
}

function contentOf(seen, file, overlay) {
  const { kind } = seen;
  if (kind === 'picture') return pictureContent(seen, file);
  if (kind === 'pdf') return pagesContent(seen, file);
  if (kind === 'table') return tableContent(seen, file);
  if (['text', 'code', 'markdown', 'office'].includes(kind)) return textContent(seen, file, overlay);
  if (['sound', 'video'].includes(kind)) {
    return playContent(seen, file, (failure) => {
      overlay.content.end();
      Object.assign(overlay, { content: null, failure });
      draw();
    });
  }
  const words = kind === 'empty' ? 'This file is empty.' : `murmur cannot show this kind of file. ${isGiven(file) ? 'You can still send it.' : 'Save it, and open it in another program.'}`;
  return { element: stageOf('of-none', 'File', note(words)), end() {} };
}

// Does it now, or asks once if changes would be lost. Returns whether it may be done now.
function mayLeave(overlay, then) {
  if (!overlay.isChanged()) {
    forget(overlay);
    return true;
  }
  overlay.asks = then;
  wantFocus('viewer-stay');
  return false;
}

function stopEdit(overlay) {
  if (overlay.edit) overlay.edit.end();
  Object.assign(overlay, { edit: null, asks: null });
  wantFocus('viewer-edit');
}
const leaveEdit = (overlay) => {
  const then = () => stopEdit(overlay);
  if (!overlay.isChanged()) then();
  else mayLeave(overlay, then);
};

async function startEdit(overlay) {
  const { content } = overlay;
  overlay.isBusy = true;
  overlay.find = null;
  draw();
  try {
    const edit = await content.edit();
    if (overlay.content === content && state.overlay === overlay) overlay.edit = edit;
    else edit.end();
  } catch (failure) {
    addProblem('The file cannot be changed now', asFailure(failure));
  }
  overlay.isBusy = false;
  draw();
  if (overlay.edit) requestAnimationFrame(() => overlay.edit && overlay.edit.element.focus({ preventScroll: true }));
}

async function finishEdit(overlay, then) {
  overlay.isBusy = true;
  draw();
  try {
    then(await overlay.edit.make());
  } catch (failure) {
    addProblem('The new file was not made', asFailure(failure));
  }
  overlay.isBusy = false;
  draw();
}

const attachEdit = (overlay) => finishEdit(overlay, (made) => {
  const files = usable([made]);
  if (!files.length) return;
  forget(overlay);
  closeOverlay();
  overlay.more.attach(files);
});

const saveEdit = (overlay) => finishEdit(overlay, (made) => {
  const link = h('a', { href: URL.createObjectURL(made), download: clean(made.name) });
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
  addDone(`Saved ${oneLine(made.name, 80)}`);
});

const stepFile = (overlay, by) => {
  const { files, at, edit } = overlay;
  if (edit || files.length < 2) return;
  overlay.at = (at + by + files.length) % files.length;
  load(overlay);
};

// Something that is on the page already stays there, with its focus and its place.
const kept = (element) => (element.isConnected ? h(element.tagName, { key: element.getAttribute('data-key'), 'data-kept': true }) : element);

function viewerSheet(overlay) {
  const { files, at, seen, content, edit, failure, find } = overlay;
  const file = files[at];
  // It was uploaded meanwhile.
  if (overlay.isAwaited && file.id) load(overlay);
  const shown = edit || content;
  const about = [edit ? 'Your changes make a new file' : kindOf(seen), !edit && size(file.size), !edit && seen && muchOf(seen)].filter(Boolean).join(', ');
  return [
    h('header', { key: 'top', class: 'line viewer-top' },
      h('div', { class: 'lines grow' }, h('h2', { id: 'overlay-title', class: 'cut medium', 'data-tip': oneLine(file.name, 400) }, oneLine(file.name, 120)), word(about, 'faint')),
      !edit && content && content.find && iconButton('MAGNIFYING_GLASS', 'Search', () => openFind(overlay), { key: 'search', tip: `Search (${COMMAND}+F)` }),
      iconButton('X', 'Close', closeOverlay, { key: 'close', id: 'viewer-close', tip: 'Close (Escape)' })),
    find !== null && !edit && findLine(overlay),
    seen && seen.cut && !edit && h('div', { key: 'cut', class: 'viewer-note' }, note('Only the start is shown. Save the file to have all of it.')),
    shown && kept(shown.element),
    !shown && h('div', { key: `state ${at}`, class: 'viewer-stage of-none' }, failure ? failedLines(overlay, file) : waitLines(overlay, file)),
    shown && shown.bar && h('div', { key: 'bar', class: 'viewer-bar' }, shown.bar()),
    overlay.asks ? askLine(overlay) : edit ? editFoot(overlay) : viewFoot(overlay, file),
  ];
}

const failedLines = (overlay) => h('div', { class: 'viewer-lost', role: 'alert' }, failureLines(overlay.failure), button('Try again', () => load(overlay)));
function waitLines(overlay, file) {
  if (!overlay.isAwaited) return waitFor('Opening the file');
  return file.failure ? h('div', { class: 'viewer-lost', role: 'alert' }, failureLines(file.failure), note('Close this, and press Try again at the file.'))
    : note(`The file goes to your computer first: ${Math.floor(file.share * 100)}%`);
}

const zoomButtons = ({ zoom }) => zoom && h('div', { key: 'zoom', class: 'line viewer-zoom' },
  h('button', { key: 'smaller', type: 'button', class: 'button viewer-sign', 'aria-label': 'Smaller', 'data-tip': 'Smaller (-)', onclick: zoom.smaller }, '−'),
  button(zoom.words(), zoom.fit, { key: 'fit', tip: 'Show all of it (0)', 'aria-label': `${zoom.words()}. Show all of it` }),
  h('button', { key: 'larger', type: 'button', class: 'button viewer-sign', 'aria-label': 'Larger', 'data-tip': 'Larger (+)', onclick: zoom.larger }, '+'));

function viewFoot(overlay, file) {
  const { files, at, more, content, isBusy } = overlay;
  return h('div', { key: 'foot', class: 'viewer-foot' },
    files.length > 1 && h('div', { key: 'files', class: 'line' },
      iconButton('CARET_RIGHT', 'The file before', () => stepFile(overlay, -1), { class: 'button bare only viewer-back', tip: 'The file before (left arrow)' }),
      h('span', { class: 'small soft' }, `File ${at + 1} of ${files.length}`),
      iconButton('CARET_RIGHT', 'The next file', () => stepFile(overlay, 1), { tip: 'The next file (right arrow)' })),
    content && content.place && h('span', { key: 'place', class: 'small soft', role: 'status' }, content.place()),
    content && zoomButtons(content),
    h('div', { key: 'acts', class: 'line viewer-acts' },
      content && content.turn && button(...content.turn),
      content && content.edit && !more.isFixed && button(isBusy ? 'Opening' : 'Edit', () => startEdit(overlay), { id: 'viewer-edit', icon: 'PENCIL_SIMPLE', blocked: isBusy && 'It is opening' }),
      !isGiven(file) && button('Save', () => saveFile(file), { icon: 'DOWNLOAD_SIMPLE', blocked: blocked() })));
}

function editFoot(overlay) {
  const { edit, more, isBusy } = overlay;
  const none = (isBusy && 'The new file is being made') || (!edit.isChanged() && 'Nothing is changed yet');
  const saves = button('Save a copy', () => saveEdit(overlay), { icon: 'DOWNLOAD_SIMPLE', look: more.attach ? '' : 'primary', bareIcon: Boolean(more.attach) && isPhone(), blocked: none });
  return h('div', { key: 'edit foot', class: 'viewer-foot' },
    zoomButtons(edit),
    h('div', { key: 'steps', class: 'line' }, button('Undo', edit.undo, { tip: `Undo (${COMMAND}+Z)`, blocked: !edit.canUndo() && 'Nothing to undo' }),
      edit.preview && button(edit.isSeen() ? 'Write' : 'Preview', edit.preview)),
    h('div', { key: 'acts', class: 'line viewer-acts' },
      button('Stop editing', () => leaveEdit(overlay)), saves,
      more.attach && button(more.word, () => attachEdit(overlay), { look: 'primary', blocked: none || (more.whyNot && more.whyNot()) })));
}

const askLine = (overlay) => h('div', { key: 'asks', class: 'viewer-foot', role: 'alert' },
  h('p', { class: 'medium' }, 'Your changes are not attached. Leave them?'),
  h('div', { class: 'line viewer-acts' }, button('Keep editing', () => stay(overlay), { id: 'viewer-stay' }),
    button('Leave the changes', () => {
      const then = overlay.asks;
      stopEdit(overlay);
      then();
    }, { look: 'danger' })));
function stay(overlay) {
  overlay.asks = null;
  draw();
}
