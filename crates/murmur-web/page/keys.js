// All keys of the page in one list, for what they do and for the help. Letters
// work only while nobody types, and only without Ctrl, Alt or Shift. So they
// never take one from the browser, the system or a screen reader. Of the keys with
// Ctrl, only K is taken, and C where nothing else is chosen.

const IS_MAC = /Mac|iPhone|iPad/.test(navigator.platform);
const COMMAND = IS_MAC ? 'Cmd' : 'Ctrl';

const isTyping = () => /^(INPUT|TEXTAREA)$/.test(document.activeElement.nodeName);
const pressedCommand = (event) =>
  (IS_MAC ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) && !event.altKey && !event.shiftKey;
const pressedAlt = (event) => event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey;
const isPlain = (event) => !event.altKey && !event.ctrlKey && !event.metaKey;

const isIn = (...views) => () => views.includes(state.view);
const isOthers = isIn('Shared', 'Person');
const inTalk = () => state.view === 'Messages' && Boolean(talk.selected);
const onMarked = (what) => Boolean(chat.made) && chat.made.withMarked(what);
const withAgent = () => ['Work', 'Messages'].includes(state.view) && openedWith();
const searchField = () => document.getElementById({ Messages: 'conversation-filter', Clipboard: 'clip-search', Settings: 'setting-search', Log: 'log-search' }[state.view]);
const asksHere = (kinds) => () => state.view === 'Home' && blocking().some((entry) => kinds.includes(isPermission(entry) ? 'permission' : entry.what.kind));
const turnView = (by) => {
  const place = VIEWS.findIndex(([view]) => view === tabOf(state.view));
  openView(VIEWS[(place + by + VIEWS.length) % VIEWS.length][0]);
};

// Where it is told, what is pressed, what that does in words, when it works, and
// what does it. That returns false if there was nothing to do. Without it, the
// browser does it or a field.
const HERE = 'Here';
const EVERYWHERE = 'Everywhere';
const WRITING = 'While you write';
// The row of the task itself takes these.
const isOnWay = () => state.view === 'Tasks' && Boolean(board.project) && board.part === 'way';
const KEYS = [
  [HERE, 'j arrowdown', 'Next in the list', null, (event) => stepHere(1, event)],
  [HERE, 'k arrowup', 'The one before', null, (event) => stepHere(-1, event)],
  [HERE, 'enter', 'Open what is marked', () => state.view !== 'Home' || !blocking().length, () => false],
  [HERE, 'a', 'Allow the marked message', asksHere(['approval']), () => answerMarked(true)],
  [HERE, 'd', 'Deny it', asksHere(['approval']), () => answerMarked(false)],
  [HERE, 'a', 'At a command: go to Allow. Enter then presses it', asksHere(['permission']), () => answerMarked(true)],
  [HERE, 'd', 'At a command: go to Deny', asksHere(['permission']), () => answerMarked(false)],
  [HERE, '1–9', 'At a question of Claude: choose', asksHere(['dialog'])],
  [HERE, 'enter', 'Answer the marked card, or add a note', asksHere(['approval', 'question', 'dialog']), () => writeInMarked()],
  [HERE, 'a d', 'In a shared room: go to Allow, or to Deny', isIn('Shared')],
  [HERE, 'w', 'Write', () => withAgent() || isOthers(), () => (!isOthers() && cannotWrite(openedWith())) || focusOn('composer')],
  [HERE, 'r', 'Reply to the marked message, or the last one', inTalk, () => onMarked('reply')],
  [HERE, 'y', 'Copy it', inTalk, () => onMarked('copy')],
  [HERE, 'e', 'Change it, while it waits or after it failed', inTalk, () => onMarked('edit')],
  [HERE, 'm', 'More for it', inTalk, () => onMarked('more')],
  [HERE, 'm', 'Move the marked task', isOnWay],
  [HERE, 'alt+arrowright', 'Move it to the next stage', isOnWay],
  [HERE, 'alt+arrowleft', 'Move it back', isOnWay],
  [HERE, 'f', 'Search in this chat', inTalk, () => Boolean(chat.made) && chat.made.openFind()],
  [HERE, 'g', 'To the newest message', inTalk, () => Boolean(chat.made) && chat.made.toNewest()],
  [HERE, 'v', 'Its work, or its messages', () => (state.view === 'Home' ? blocking().length > 0 : withAgent() && !isGroup(withAgent())), () => changeSide()],
  [HERE, '/', 'Search here', () => ['Messages', 'Clipboard', 'Settings', 'Log'].includes(state.view), () => search()],
  [HERE, '/', 'Find anything', () => !['Messages', 'Clipboard', 'Settings', 'Log'].includes(state.view), () => search()],
  [HERE, 'alt+arrowdown', 'Next chat', isIn('Messages'), () => stepConversation(1)],
  [HERE, 'alt+arrowup', 'The one before', isIn('Messages'), () => stepConversation(-1)],
  [HERE, 'alt+o', 'Attach files', () => state.view === 'Messages' && Boolean(talk.selected), () => attachTo(talk.selected)],
  [HERE, 'ctrl+c', 'Copy the chosen item', isIn('Clipboard'), () => !isTyping() && !String(getSelection()) && Boolean(chat.made) && chat.made.copyClip()],
  [HERE, 'escape', 'Back', () => isAlone() || typeof talk.find === 'string' || Boolean(state.opened) || (state.view === 'Messages' && isSplit()), () => leave()],
  [EVERYWHERE, `1–${TABS.length}`, 'Open a view'],
  [EVERYWHERE, 'alt+pagedown', 'Next view', null, () => turnView(1)],
  [EVERYWHERE, 'alt+pageup', 'The one before', null, () => turnView(-1)],
  [EVERYWHERE, 'ctrl+k', 'Find anything, and do it', null, () => openOverlay(finder('go'))],
  ...ACTIONS.filter((action) => action.keys).map(({ keys: pressed, name, when: may, run }) => [EVERYWHERE, pressed, name, may, run]),
  [EVERYWHERE, 's', 'Choose a room', null, () => chooseRoom()],
  [EVERYWHERE, 'ctrl++ ctrl+-', 'Larger or smaller'],
  [WRITING, 'enter', 'Send', withAgent],
  [WRITING, 'shift+enter', 'New line', withAgent],
  [WRITING, 'escape', 'Leave the field. Letters are keys again'],
];

// Such as `ctrl+k`, `alt+n`, `j` or `enter`.
function nameOfPress(event) {
  // On a Mac, Alt with a letter types another character.
  const key = event.altKey && /^Key[A-Z]$/.test(event.code || '') ? event.code.slice(3).toLowerCase() : event.key.toLowerCase();
  if (pressedCommand(event)) return `ctrl+${key}`;
  if (pressedAlt(event)) return `alt+${key}`;
  if (!isPlain(event) || (event.shiftKey && /^[a-z0-9]$/.test(key))) return null;
  return key;
}

function onKey(event) {
  if (event.isComposing || state.phase !== 'ready') return;
  if (state.menu) {
    if (event.key === 'Escape') {
      // The browser would also close the dialog that the menu is in.
      event.preventDefault();
      closeMenu();
    }
    return;
  }
  // Dialogs have their own keys, but the browser's must not act behind them.
  const used = state.overlay ? overlayKey(event) : (layout.isOpen ? layoutKey(event) : pageKey(event));
  if (used) event.preventDefault();
}

// Returns whether the key was used.
function pageKey(event) {
  const name = nameOfPress(event);
  if (!name) return false;
  if (isTyping()) {
    if (name === 'escape') return leaveField();
    if (document.activeElement.id === 'clip-search' && /^arrow(up|down)$/.test(name)) {
      if (chat.made) chat.made.stepClip(name === 'arrowdown' ? 1 : -1);
      return true;
    }
    if (name !== 'f1' && !/^(ctrl|alt)\+/.test(name)) return false;
  }
  if (name.length === 1 && name !== '?' && !prefs.letters) return false;
  // Held down, a key could act on more than the Human has seen.
  if (event.repeat && !/arrow|page|^[jk]$/.test(name)) return /^[a-z0-9/?]$/.test(name);
  if (/^[1-9]$/.test(name) && state.view === 'Home' && inboxScript.made && inboxScript.made.chooseMarked(Number(name))) return true;
  const view = TABS[Number(name) - 1];
  if (view) {
    openTab(view[0]);
    return true;
  }
  const found = KEYS.find(([, pressed, , when, run]) => run && pressed.split(' ').includes(name) && (!when || when()));
  return Boolean(found) && found[4](event) !== false;
}

function focusOn(id) {
  const element = document.getElementById(id);
  if (!element) return false;
  element.focus({ focusVisible: true });
  return true;
}

function search() {
  const found = searchField();
  if (!found) return openOverlay(finder('go'));
  found.focus();
  return found.select();
}

// A page cannot close itself, so Escape only leaves what is being typed in. What
// is around the field is marked then, so that the keys go on from there.
function leaveField() {
  const active = document.activeElement;
  const card = active.closest('[data-card]');
  active.blur();
  if (card) card.focus();
  else if (active.closest('.composer')) focusOn('messages');
  return true;
}

function leave() {
  if (typeof talk.find === 'string' && chat.made) return chat.made.closeFind();
  if (isAlone() || state.opened) return goBack();
  const chosen = document.querySelector('#conversations .selected');
  if (!chosen || document.activeElement === chosen) return false;
  return chosen.focus({ focusVisible: true });
}

function changeSide() {
  if (state.view === 'Home') {
    const entry = markedEntry();
    const who = entry && whoWaits(entry.what);
    return who ? goTo({ room: entry.room, view: 'Work', who }) : false;
  }
  const who = withAgent();
  if (state.view === 'Work') return openConversation(who);
  return agentAt(who) ? openAgent(who) : false;
}

function chooseRoom() {
  if (rooms().length < 2 || !document.getElementById('rooms')) return openView('Rooms');
  return toggleRooms();
}

// The place of what was marked last. If it is gone, the next is in its place.
const lastMark = { area: '', place: 0 };

// Where one card fills the screen, they turn it.
const stepHere = (by, event) => (state.view === 'Home' && isPhone() && inboxScript.made && inboxScript.made.stepCard(by)) || stepItem(by, event);

const LISTS = () => ['#conversations', '#messages', '#clips', `${viewArea()} .scroll`];
// Where the arrows scroll by themselves, only the letters go from one to another.
function stepItem(by, event) {
  const active = document.activeElement;
  if (active.getAttribute('role') === 'radio' || active.closest('.jumps')) return false;
  const area = active.closest('#side, .scroll') || LISTS().map((list) => document.querySelector(list)).find(Boolean) || document.getElementById('side');
  if (/^Arrow/.test(event.key) && area.id === 'messages') return false;
  const all = [...area.querySelectorAll('[data-item], button.row, .fold-line')].filter((one) => one.offsetParent);
  const place = all.indexOf(active.closest('[data-item], button.row, .fold-line'));
  let next = place + by;
  if (place < 0) {
    if (area.id === 'messages') next = all.length - 1;
    else next = lastMark.area === area.id ? lastMark.place : Math.max(all.findIndex((one) => one.matches('.selected')), 0);
  }
  next = Math.min(Math.max(next, 0), all.length - 1);
  if (!all[next]) return false;
  Object.assign(lastMark, { area: area.id, place: next });
  all[next].focus({ focusVisible: true });
  all[next].scrollIntoView({ block: 'nearest' });
  return true;
}
