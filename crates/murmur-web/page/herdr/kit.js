// The few parts that everything here is made of.

// The whole page is as small as a phone. `isPhone` asks for the pane of the open view.
const isSmall = () => innerWidth < PHONE;

const bit = (kind, ...kids) => h('span', { class: kind }, ...kids);
const dim = (...kids) => bit('dim', ...kids);

// A word that can be pressed. `name` is for screen readers.
const wordKey = (text, run, name = null, more = {}) => button(text, run, { ...more, 'aria-label': name, class: `hd-key ${more.class || ''}` });

// Every menu can be reached by such a button, without a right-click.
const menuKeyFor = (name, menu, text = '⋮') => wordKey(text, (event) => openMenu(menu(), event.currentTarget), `Menu of ${name}`, { class: 'hd-more', 'aria-haspopup': 'menu' });

const rowButton = (isNow, options, onclick, ...kids) => h('button', {
  type: 'button', onclick, 'aria-current': isNow ? 'true' : null, ...options, class: `hd-row ${isNow ? 'now' : ''} ${options.class || ''}`,
}, ...kids);

const mark = (name) => h('span', { class: `hd-mark ${name}`, 'aria-hidden': 'true' }, STATES[name][ui.marks]);
const stateWord = (name) => bit(`state ${name}`, name);
