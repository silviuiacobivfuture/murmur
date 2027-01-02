// A button that opens a few choices, each with an explanation.
//
// The open menu is { id, options, current, choose }, where an option is a value,
// a name and what it means. `why` tells why nothing can be chosen now. With
// `isActions` nothing is chosen but done, and an option has also its icon and
// the reason why it cannot be done now. One without a button has its place in `at`,
// and in `from` what gets the focus back. `title` draws what is above the entries.

const isMenuOpen = (id) => Boolean(state.menu && state.menu.id === id);

function toggleMenu(menu) {
  if (isMenuOpen(menu.id)) {
    closeMenu();
    return;
  }
  state.menu = menu;
  wantFocus(`menu-${Math.max(menu.options.findIndex(([value]) => value === menu.current), 0)}`);
}

// `why` is why nothing can be chosen now, if that is so.
function menuButton(id, label, text, options, current, choose, why = null, isActions = false) {
  const toggle = () => toggleMenu({ id, label, options, current, choose, isActions });
  const reason = blocked() || why;
  return h('button', {
    type: 'button', id, class: 'button menu-button', 'aria-label': label, 'aria-haspopup': 'menu',
    'aria-expanded': String(isMenuOpen(id)), 'aria-disabled': reason ? 'true' : null,
    'data-tip': reason, 'data-why': reason ? '' : null, onclick: reason ? null : toggle,
  }, h('span', { class: 'cut grow' }, text), svg('svg', { class: 'arrow', viewBox: '0 0 10 6', 'aria-hidden': 'true' },
    svg('path', { d: 'M0 0h10L5 6z' })));
}

function closeMenu() {
  const { menu } = state;
  state.menu = null;
  if (!menu) return;
  // At once, so that a dialog that opens now gives it back there.
  const from = menu.from || document.getElementById(menu.id);
  if (from) from.focus({ preventScroll: true });
  wantFocus(menu.id);
}

function drawMenu() {
  const box = document.getElementById('menu');
  const { menu } = state;
  const anchor = menu && (menu.at || document.getElementById(menu.id));
  if (!anchor) state.menu = null;
  box.hidden = !anchor;
  if (!anchor) return;
  // A dialog is above everything else, and nothing outside it can be pressed.
  const opener = document.getElementById(menu.id);
  const parent = (state.overlay && opener && opener.closest('dialog')) || document.body;
  if (box.parentNode !== parent) parent.append(box);
  const why = menu.why && menu.why();
  show(box, h('div', { role: 'menu', 'aria-label': menu.label }, menu.title && menu.title(), menu.options.map(([value, name, about, glyph, cannot], index) => {
    const reason = why || cannot;
    return h('button', {
      key: `${value} ${name}`, type: 'button', id: `menu-${index}`, role: menu.isActions ? 'menuitem' : 'menuitemradio', 'aria-checked': menu.isActions ? null : String(value === menu.current),
      class: `choice ${value === menu.current ? 'selected' : ''}`,
      'aria-disabled': reason ? 'true' : null,
      onclick: reason ? null : () => {
        closeMenu();
        menu.choose(value);
      },
    }, glyph || value === menu.current ? icon(glyph || 'CHECK', 16, 'own') : h('span', { class: 'no-icon' }),
    h('span', null, h('span', { class: 'medium' }, name), h('span', { class: 'small soft' }, cannot || about)));
  }), why && note(why)));
  const about = menu.at || anchor.getBoundingClientRect();
  const { width, height } = box.getBoundingClientRect();
  const below = about.bottom + 4;
  const top = below + height > innerHeight - 8 ? Math.max(8, about.top - height - 4) : below;
  box.style.top = `${top}px`;
  box.style.left = `${Math.max(8, menu.at ? Math.min(about.left, innerWidth - 8 - width) : Math.min(about.right, innerWidth - 8) - width)}px`;
}

const menuBox = document.getElementById('menu');
menuBox.addEventListener('keydown', (event) => {
  const by = isPlain(event) && { ArrowDown: 1, ArrowUp: -1, j: 1, k: -1 }[event.key];
  if (event.key === 'Tab') closeMenu();
  const items = [...menuBox.querySelectorAll('button')];
  const place = { Home: 0, End: items.length - 1 }[event.key] ?? (by && (items.indexOf(document.activeElement) + by + items.length) % items.length);
  if (!items[place]) return;
  event.preventDefault();
  items[place].focus();
});
// Drawing again keeps the menu at its button.
document.addEventListener('scroll', (event) => {
  if (state.menu && !menuBox.contains(event.target)) draw();
}, true);
document.addEventListener('pointerdown', (event) => {
  if (!state.menu || menuBox.contains(event.target)) return;
  const button = event.target.closest('button');
  // Its own button closes it with the click.
  if (button && button.id === state.menu.id) return;
  state.menu = null;
  draw();
});
