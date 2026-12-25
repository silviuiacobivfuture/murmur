// A button that opens a few choices, each with an explanation.
//
// The open menu is { id, options, current, choose }, where an option is a value,
// a name and what it means.

function menuButton(id, label, text, options, current, choose) {
  const open = state.menu && state.menu.id === id;
  const toggle = () => {
    if (open) closeMenu();
    else {
      const place = Math.max(options.findIndex(([value]) => value === current), 0);
      state.menu = { id, label, options, current, choose };
      wantFocus(`menu-${place}`);
    }
  };
  const reason = blocked();
  return h('button', {
    type: 'button', id, class: 'button menu-button', 'aria-label': label, 'aria-haspopup': 'menu',
    'aria-expanded': String(Boolean(open)), 'aria-disabled': reason ? 'true' : null,
    'data-tip': reason, 'data-why': reason ? '' : null, onclick: reason ? null : toggle,
  }, h('span', { class: 'cut grow' }, text), svg('svg', { class: 'arrow', viewBox: '0 0 10 6', 'aria-hidden': 'true' },
    svg('path', { d: 'M0 0h10L5 6z' })));
}

function closeMenu() {
  const { menu } = state;
  state.menu = null;
  if (menu) wantFocus(menu.id);
}

function drawMenu() {
  const box = document.getElementById('menu');
  const { menu } = state;
  const anchor = menu && document.getElementById(menu.id);
  if (!anchor) state.menu = null;
  box.hidden = !anchor;
  if (!anchor) return;
  show(box, h('div', { role: 'menu', 'aria-label': menu.label }, menu.options.map(([value, name, about], index) =>
    h('button', {
      key: name, type: 'button', id: `menu-${index}`, role: 'menuitemradio', 'aria-checked': String(value === menu.current),
      class: `choice ${value === menu.current ? 'selected' : ''}`,
      onclick: () => {
        closeMenu();
        menu.choose(value);
      },
    }, value === menu.current ? icon('CHECK', 15, 'own') : h('span', { class: 'no-icon' }),
    h('span', null, h('span', { class: 'medium' }, name), h('span', { class: 'small soft' }, about))))));
  const about = anchor.getBoundingClientRect();
  const { width, height } = box.getBoundingClientRect();
  const below = about.bottom + 4;
  const top = below + height > innerHeight - 8 ? Math.max(8, about.top - height - 4) : below;
  box.style.top = `${top}px`;
  box.style.left = `${Math.max(8, Math.min(about.right, innerWidth - 8) - width)}px`;
}

const menuBox = document.getElementById('menu');
menuBox.addEventListener('keydown', (event) => {
  const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (event.key === 'Tab') closeMenu();
  if (!by) return;
  event.preventDefault();
  const items = [...menuBox.querySelectorAll('button')];
  items[(items.indexOf(document.activeElement) + by + items.length) % items.length].focus();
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
