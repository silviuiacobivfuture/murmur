// The window's shortcuts, as far as a browser leaves them to a page.

const IS_MAC = /Mac|iPhone|iPad/.test(navigator.platform);
const COMMAND = IS_MAC ? 'Cmd' : 'Ctrl';

const isTyping = () => /^(INPUT|TEXTAREA)$/.test(document.activeElement.nodeName);
const pressedCommand = (event) =>
  (IS_MAC ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) && !event.altKey && !event.shiftKey;
const pressedAlt = (event) => event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey;
const isPlain = (event) => !event.altKey && !event.ctrlKey && !event.metaKey;

function onKey(event) {
  if (event.isComposing || state.phase !== 'ready') return;
  if (state.menu) {
    if (event.key === 'Escape') closeMenu();
    return;
  }
  // Dialogs have their own keys, but the browser's must not act behind them.
  const used = state.overlay ? overlayKey(event) : (layout.isOpen ? layoutKey(event) : pageKey(event));
  if (used) event.preventDefault();
}

// Returns whether the key was used.
function pageKey(event) {
  if (pressedCommand(event)) return commandKey(event);
  if (pressedAlt(event)) return altKey(event);
  if (!isPlain(event)) return false;
  if (event.key === 'F1' || (event.key === '?' && !isTyping())) openOverlay({ kind: 'help' });
  else if (event.key === 'Escape') return leaveField();
  else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') return arrow(event);
  else if (state.view === 'Home' && !isTyping() && !event.shiftKey) return approvalKey(event.key);
  else return false;
  return true;
}

function commandKey(event) {
  const view = TABS[Number(event.key) - 1];
  if (/^[1-9]$/.test(event.key) && view) {
    openView(view[0]);
    if (view[0] === 'Messages') wantFocus('composer');
    return true;
  }
  switch (event.key.toLowerCase()) {
    case 'k': openOverlay(finder('go')); return true;
    case 'r': retryNow(); return true;
    // Without a use for them, these keep the browser's own meaning.
    case 'd':
      if (!notices.problems.length) return false;
      dismissProblem();
      return true;
    case 'l':
      if (!state.status || !state.status.pin_set) return false;
      toggleLock();
      return true;
    case 'f': {
      const search = document.getElementById({ Messages: 'conversation-filter', Clipboard: 'clip-search' }[state.view]);
      if (!search) return false;
      search.focus();
      search.select();
      return true;
    }
    case 'o':
      if (state.view !== 'Messages' || !talk.selected) return false;
      attachTo(talk.selected);
      return true;
    case 'c':
      if (state.view !== 'Clipboard' || isTyping() || String(getSelection())) return false;
      return copyClip();
    default: return false;
  }
}

function altKey(event) {
  // On a Mac, Alt with a letter types another character.
  if (event.code === 'KeyN') openOverlay(finder('write'));
  else if (event.key === 'PageDown' || event.key === 'PageUp') {
    const place = VIEWS.findIndex(([view]) => view === (state.view === 'Work' ? 'Agents' : state.view));
    const by = event.key === 'PageDown' ? 1 : -1;
    openView(VIEWS[(place + by + VIEWS.length) % VIEWS.length][0]);
  } else if (state.view === 'Messages' && /^Arrow(Up|Down)$/.test(event.key)) {
    stepConversation(event.key === 'ArrowDown' ? 1 : -1);
  } else return false;
  return true;
}

// A page cannot close itself, so Escape only leaves what is being typed in.
function leaveField() {
  if (!isTyping()) return false;
  document.activeElement.blur();
  return true;
}

// Moves between the rows of a list. Without a focus it starts in the navigation.
function arrow(event) {
  const by = event.key === 'ArrowDown' ? 1 : -1;
  const active = document.activeElement;
  if (active.id === 'clip-search') {
    stepClip(by);
    return true;
  }
  if (isTyping() || active.getAttribute('role') === 'radio') return false;
  if (active === document.body || active.id === 'main') {
    const tab = document.getElementById(`view-${TABS.findIndex(([view]) => view === tabOf(state.view))}`);
    // A phone hides the navigation beside an open conversation.
    if (!tab) return false;
    tab.focus();
    return true;
  }
  const area = active.closest('#side, .scroll');
  if (!area || !active.classList.contains('row')) return false;
  const rows = [...area.querySelectorAll('button.row')];
  // Rows of a long list are not in the order in which they are shown.
  rows.sort((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top);
  const next = rows[rows.indexOf(active) + by];
  if (next) next.focus();
  return true;
}
