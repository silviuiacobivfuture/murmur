// Saving files, copying text, and files dragged onto the page.

// Larger files go to the browser at once, which shows their progress. Smaller
// ones are fetched first, so that an error can be explained here.
const SMALL = 32 * 1000 * 1000;

async function saveFile(file) {
  const name = oneLine(file.name, 80);
  const link = document.createElement('a');
  link.download = clean(file.name);
  link.href = apiPath(`file/${hex(file.hash)}`, file.room);
  if (file.size > SMALL) {
    link.click();
    addDone(`Saving ${name} with the browser`);
    draw();
    return;
  }
  const id = nextAction;
  nextAction += 1;
  pending.set(id, { kind: 'save' });
  draw();
  try {
    const response = await fetch(link.href, { cache: 'no-store' }).catch(() => { throw OFFLINE; });
    if (response.status === 401) signOut();
    if (!response.ok) throw await response.json().catch(() => OFFLINE);
    const blob = await response.blob().catch(() => { throw OFFLINE; });
    link.href = URL.createObjectURL(blob);
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 60000);
    addDone(`Saved ${name}`);
  } catch (failure) {
    addProblem(`${name} was not saved`, failure);
  }
  pending.delete(id);
  draw();
}

// The page has no encrypted connection of its own, so browsers do not offer it
// their newer clipboard functions.
function copyText(text, done) {
  const field = document.createElement('textarea');
  const { activeElement } = document;
  // An open dialog keeps the focus inside.
  const parent = document.querySelector('dialog[open]') || document.body;
  let copied = false;
  const copy = (event) => {
    // The copy is exact: only what is shown is cleaned.
    event.clipboardData.setData('text/plain', text);
    event.preventDefault();
    event.stopImmediatePropagation();
    copied = true;
  };
  field.className = 'hidden';
  field.readOnly = true;
  field.value = '.';
  parent.append(field);
  field.select();
  document.addEventListener('copy', copy, true);
  document.execCommand('copy');
  document.removeEventListener('copy', copy, true);
  field.remove();
  if (activeElement) activeElement.focus({ preventScroll: true });
  if (copied) addDone(done);
  else {
    addProblem('Nothing was copied', {
      code: 'page.copy',
      message: 'the browser did not allow it',
      why: 'browsers let a page copy only right after a click or key',
      fix: 'try again, or select the text and copy it yourself',
    });
  }
  draw();
  return copied;
}

// Whoever is under the pointer, or else the open conversation.
const dropGoesTo = () =>
  state.drag.target || (state.view === 'Messages' && talk.selected) || null;

const hasFiles = (event) => event.dataTransfer && [...event.dataTransfer.types].includes('Files');

function watchDrag() {
  let leaving = null;
  const end = () => {
    state.drag = { active: false, target: null };
    draw();
  };
  document.addEventListener('dragover', (event) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    clearTimeout(leaving);
    const able = state.phase === 'ready' && state.status && state.status.room && !state.overlay;
    event.dataTransfer.dropEffect = able ? 'copy' : 'none';
    const over = event.target.closest && event.target.closest('[data-drop]');
    const target = over ? over.getAttribute('data-drop') : null;
    if (state.drag.active === able && state.drag.target === target) return;
    state.drag = { active: able, target };
    draw();
  });
  // This also fires between two elements of the page.
  document.addEventListener('dragleave', () => {
    clearTimeout(leaving);
    leaving = setTimeout(end, 120);
  });
  document.addEventListener('drop', (event) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    const to = dropGoesTo();
    const able = state.drag.active;
    end();
    if (able) dropped(event.dataTransfer, to);
  });
}

function dropped(data, to) {
  if (cannotWrite(to)) return;
  if (refuseFolder(data.items)) {
    draw();
    return;
  }
  const files = usable([...data.files]);
  if (!files.length) return;
  if (to) attach(to, files);
  else openOverlay(finder('files', files));
}

// Says it if there is a folder, which a browser cannot give away as one file.
function refuseFolder(items) {
  const folder = [...items || []].some((item) => {
    const entry = item.webkitGetAsEntry && item.webkitGetAsEntry();
    return entry && entry.isDirectory;
  });
  if (folder) {
    addProblem('The folder was not attached', {
      code: 'page.folder',
      message: 'folders cannot be sent',
      why: 'murmur sends single files',
      fix: 'pack the folder into one file, or choose the files in it',
    });
  }
  return folder;
}

function dropHint() {
  const hint = document.getElementById('hint');
  hint.hidden = !state.drag.active;
  if (hint.hidden) return;
  const to = dropGoesTo();
  show(hint, icon('PAPERCLIP', 18, 'accent'), to && isGone(to) ? `${titleOf(to)} was removed from this room` : to
    ? `Drop to attach to a message for ${nameIn(to)}`
    : 'Drop to choose who gets the files, or drop on an agent');
}
