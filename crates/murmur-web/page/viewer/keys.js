// The search in a file, and the keys of the viewer.

function openFind(overlay) {
  if (overlay.find === null) overlay.find = '';
  wantFocus('viewer-find');
}

function findNowIn(overlay, words) {
  Object.assign(overlay, { find: words, looked: words, hits: overlay.content.find(words), hit: 0 });
  if (overlay.hits) overlay.content.goToHit(0);
}

function closeFind(overlay) {
  overlay.content.find('');
  Object.assign(overlay, { find: null, hits: 0, hit: 0 });
  wantFocus('viewer-close');
}

function stepFind(overlay, by) {
  if (!overlay.hits) return;
  overlay.hit = (overlay.hit + by + overlay.hits) % overlay.hits;
  overlay.content.goToHit(overlay.hit);
  draw();
}

// A large file is looked through once the writing stops for a moment.
let waits = null;
const findLine = (overlay) => h('div', { key: 'find', class: 'line viewer-find' },
  field('viewer-find', 'Search in this file', overlay.find, (words) => {
    overlay.find = words;
    clearTimeout(waits);
    waits = setTimeout(() => {
      if (state.overlay !== overlay || overlay.find !== words) return;
      findNowIn(overlay, words);
      draw();
    }, 180);
  }, { icon: 'MAGNIFYING_GLASS', enterkeyhint: 'search' }),
  h('span', { class: 'small soft viewer-count', role: 'status' }, overlay.hits ? `${overlay.hit + 1} of ${overlay.hits}` : overlay.find && overlay.looked === overlay.find && 'Not found'),
  iconButton('ARROW_UP', 'The one before', () => stepFind(overlay, -1), { tip: 'The one before (Shift+Enter)' }),
  iconButton('ARROW_DOWN', 'The next one', () => stepFind(overlay, 1), { tip: 'The next one (Enter)' }),
  iconButton('X', 'Close the search', () => closeFind(overlay)));

const isPlayer = (element) => /^(AUDIO|VIDEO)$/.test(element.nodeName);

// What moves the content up and down, wherever the focus is.
function scrollBy(element, key) {
  const page = element.clientHeight * 0.9;
  const by = { ArrowDown: 60, ArrowUp: -60, PageDown: page, PageUp: -page, Home: -element.scrollHeight, End: element.scrollHeight }[key];
  if (by === undefined) return false;
  element.scrollBy({ top: by });
  return true;
}

// Returns whether the key was used.
function viewerKey(event) {
  const { overlay } = state;
  const { edit, content } = overlay;
  const { key } = event;
  const pressed = nameOfPress(event);
  if (overlay.asks) {
    if (key !== 'Escape') return false;
    stay(overlay);
    return true;
  }
  if (edit) return editKey(event, overlay, pressed);
  if (pressed === 'ctrl+f' && content && content.find) {
    openFind(overlay);
    return true;
  }
  if (document.activeElement.id === 'viewer-find') {
    if (key === 'Enter') stepFind(overlay, event.shiftKey ? -1 : 1);
    else if (key === 'Escape') closeFind(overlay);
    return key === 'Enter' || key === 'Escape';
  }
  if (key === 'Escape' && overlay.find !== null) {
    closeFind(overlay);
    return true;
  }
  if (!isPlain(event) || isPlayer(document.activeElement)) return false;
  if (content && content.key && content.key(event)) return true;
  return moveKey(event, overlay, content);
}

function editKey(event, overlay, pressed) {
  const { edit } = overlay;
  const isAgain = pressed === 'ctrl+y' || ((IS_MAC ? event.metaKey : event.ctrlKey) && event.shiftKey && event.key.toLowerCase() === 'z');
  // A field of its own, such as the one for a text on a picture, has its own Undo.
  if ((pressed === 'ctrl+z' || isAgain) && document.activeElement.id !== 'mark-text') {
    if (isAgain) edit.redo();
    else edit.undo();
    return true;
  }
  if (edit.key && edit.key(event)) return true;
  if (event.key !== 'Escape') return !isTyping() && isPlain(event) && zoomKey(event, edit);
  leaveEdit(overlay);
  return true;
}

function zoomKey({ key }, { zoom }) {
  const does = zoom && { '+': zoom.larger, '=': zoom.larger, '-': zoom.smaller, 0: zoom.fit }[key];
  if (does) does();
  return Boolean(does);
}

function moveKey(event, overlay, content) {
  const { key } = event;
  const element = content && content.element;
  const isInside = element && document.activeElement === element;
  if (key === 'ArrowLeft' || key === 'ArrowRight') {
    // What is wider than the sheet moves sideways first.
    if (isInside && element.scrollWidth > element.clientWidth + 1) return false;
    stepFile(overlay, key === 'ArrowRight' ? 1 : -1);
    return true;
  }
  if (content && zoomKey(event, content)) return true;
  return Boolean(element) && !isInside && scrollBy(element, key);
}
