// The dialogs of herdr: the list of keys, names, a question before closing, and settings.

const barTitle = (title) => h('header', { class: 'line hd-bar-title' }, h('h2', { id: 'overlay-title', class: 'cut grow' }, title),
  wordKey('× esc', closeOverlay, 'Close'));

function openKeys() {
  ui.mode = '';
  openOverlay({ kind: 'herdr-keys', view: keysView, query: '', onkey: keysKey });
}

function keysKey(event) {
  if (event.key !== '/' || isTyping()) return false;
  wantFocus('hd-key-filter');
  return true;
}

// Every line can be pressed, so the list is also a menu.
function keysView(overlay) {
  const found = COMMANDS.filter(([group, keys, text]) => contains(overlay.query, group, keys, text));
  const groups = [...new Set(found.map(([group]) => group))];
  return [
    barTitle('keybinds'),
    field('hd-key-filter', '/ filter by command or shortcut', overlay.query, (text) => { overlay.query = text; }),
    h('p', { key: 'prefix', class: 'dim' }, 'First ctrl+b, then one of these. In a view the keys of murmur count too: press ? there to see them.'),
    h('div', { key: 'keys', class: 'scroll hd-keys' }, groups.map((group) => h('section', { key: group }, h('h3', { class: 'ink-head' }, group),
      found.filter(([own]) => own === group).map(([, keys, text, run]) => rowButton(false, {
        key: keys, 'aria-disabled': run ? null : 'true',
      }, run && (() => {
        closeOverlay();
        run();
      }), h('kbd', null, keys), bit('cut grow', text)))))),
    !found.length && h('p', { key: 'none', class: 'dim' }, 'no matching keybinds'),
  ];
}

function askName(title, name, save, about) {
  openOverlay({ kind: 'herdr-ask', view: nameAskView, title, name, save, about, focus: 'hd-name', onkey: nameKey });
}

function nameKey(event) {
  if (!event.ctrlKey || event.key.toLowerCase() !== 'c' || String(getSelection()) || event.target.selectionStart !== event.target.selectionEnd) return false;
  state.overlay.name = '';
  draw();
  return true;
}

function nameAskView(overlay) {
  overlay.submit = () => {
    overlay.save(shortName(overlay.name));
    closeOverlay();
  };
  return [
    barTitle(overlay.title),
    field('hd-name', overlay.title, overlay.name, (text) => { overlay.name = text; }, { maxlength: 60 }),
    overlay.about && note(overlay.about),
    h('div', { key: 'ends', class: 'line' }, button('↵ save', overlay.submit, { look: 'primary' }), button('^c clear', () => {
      overlay.name = '';
      wantFocus('hd-name');
    }), button('esc cancel', closeOverlay, { id: 'confirm-cancel' })),
  ];
}

const sureView = ({ title, detail, note: about, submit }) => [
  barTitle(title), h('p', { class: 'strong' }, detail), note(about),
  h('div', { key: 'ends', class: 'line' }, button('↵ confirm', submit, { id: 'hd-sure', look: 'primary' }), button('esc cancel', closeOverlay, { id: 'confirm-cancel' })),
];

// A workspace is a room, and those are made here or come by an invitation.
const newSpaceView = () => [
  barTitle('new workspace'),
  note('A workspace is a room of murmur. Make a new room, or accept an invitation. It then appears in the list by itself.'),
  h('div', { key: 'ends', class: 'line wraps' }, button('New room', () => inTheRoom(({ roomEdit }) => roomEdit('create')), { id: 'hd-new-room', icon: 'PLUS', blocked: whyNotManage() }), acceptButton(), button('esc cancel', closeOverlay, { id: 'confirm-cancel' })),
];

function herdrSettings() {
  const choose = (name) => (value) => {
    ui[name] = value;
    draw();
  };
  return [
    barTitle('settings'),
    pageSettings(),
    h('div', { key: 'marks', class: 'line wraps' }, word('Indicators', 'medium'), segmented('Indicators', [['dots', 'CIRCLE_DASHED', 'dots ● ○'], ['symbols', 'CHECK', 'symbols × ✓']], ui.marks, choose('marks'))),
    h('div', { key: 'sort', class: 'line wraps' }, word('Agents', 'medium'), segmented('Agents', [['grouped', 'STACK', 'grouped'], ['priority', 'BELL_RINGING', 'priority']], ui.sort, choose('sort'))),
    h('div', { key: 'ends', class: 'line' }, button('All settings of murmur', () => {
      closeOverlay();
      openView('Settings');
    }, { icon: 'GEAR' })),
  ];
}
