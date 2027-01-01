// A menu of actions, and the line that takes the last one back.

const UNDO_LASTS = 12000;

// The menu of some entries. Each is { name, about, icon, run, blocked }.
const menuOf = (id, label, entries) => ({
  id, label, isActions: true,
  options: entries.map((entry) => [entry.name, entry.name, entry.about, entry.icon, entry.blocked]),
  choose: (name) => entries.find((entry) => entry.name === name).run(),
});
const dotsButton = (id, label, open) => iconButton('DOTS_THREE_VERTICAL', label, open, { id, 'aria-haspopup': 'menu', 'aria-expanded': String(isMenuOpen(id)) });
const actionMenu = (id, label, entries) => dotsButton(id, label, () => toggleMenu(menuOf(id, label, entries)));

// Says what was done, and how to take it back. `back` is where the focus goes
// afterwards, since what had it is often gone.
function offerUndo(words, undo, back = 'main') {
  state.undo = { words, undo, back };
  say(`${words}. Undo is possible for a moment.`);
  wantFocus('undo');
  waitForUndo(state.undo);
}

function waitForUndo(offered) {
  setTimeout(() => {
    if (state.undo !== offered) return;
    // Nobody loses it while reaching for it.
    const line = document.getElementById('undo-line');
    if (line && line.matches(':hover')) waitForUndo(offered);
    else dropUndo();
  }, UNDO_LASTS);
}

function dropUndo() {
  const { undo } = state;
  const line = document.getElementById('undo-line');
  const hadFocus = line && line.contains(document.activeElement);
  state.undo = null;
  if (undo && hadFocus) wantFocus(undo.back);
  else draw();
}

// Goes anywhere in a view, since it lies above all of it.
const undoLine = () => state.undo && h('div', { key: 'undo', id: 'undo-line', role: 'group', 'aria-label': 'Undo', onkeydown: (event) => {
  if (event.key !== 'Escape') return;
  event.stopPropagation();
  dropUndo();
} }, icon('CHECK', 16, 'good'), h('span', { class: 'grow' }, state.undo.words),
button('Undo', () => {
  const { undo } = state.undo;
  dropUndo();
  undo();
}, { id: 'undo', icon: 'ARROW_BEND_UP_LEFT' }), iconButton('X', 'Dismiss', dropUndo));
