// Pages of the guide, and the list of keys that do something now. `KEYS` in keys.js says when that is.

const KEY_NAMES = {
  arrowdown: '↓', arrowup: '↑', ctrl: COMMAND, alt: 'Alt', shift: 'Shift', enter: 'Enter', escape: 'Esc', pagedown: 'Page Down', pageup: 'Page Up', f1: 'F1',
};
const labelOfKey = (key) => KEY_NAMES[key] || (/^1./.test(key) ? key : key.toUpperCase());
// `ctrl++` is Ctrl with +.
const partsOfPress = (press) => press.split(/\+(?!$)/).map(labelOfKey);

// The guide, by what each page is about. The one for the open view comes first.
const GUIDE_PAGES = [
  ['start', 'Getting started', ['Guide']], ['flows', 'What you can do with murmur', ['Home']], ['tasks', 'Tasks, goals and checks', ['Tasks', 'Task']], ['plane', 'Plane', ['Plane']],
  ['work', 'How a room works', ['Agents', 'Work']], ['messages', 'Messages and files', ['Messages', 'Transfers']], ['approvals', 'Approvals', []], ['rooms', 'Rooms and other people', ['Rooms']],
  ['screens', 'The window, the page and your phone', ['Settings', 'More', 'Search']], ['afar', 'Your other machines', ['Machines']], ['clipboard', 'The shared clipboard', ['Clipboard']], ['security', 'Security and the PIN', []], ['trouble', 'When something does not work', []],
];
function guidePart() {
  const at_ = document.querySelector('meta[name="guide"]');
  if (!at_) return null;
  const isHere = ([, , views]) => views.includes(state.view);
  const all = [...GUIDE_PAGES.filter(isHere), ...GUIDE_PAGES.filter((one) => !isHere(one))];
  return h('section', { key: 'guide' }, h('h3', { class: 'heading' }, 'Read how it works'),
    h('ul', { class: 'guide-links' }, all.map((one) => h('li', { key: one[0] }, h('a', { class: 'button', href: `${at_.getAttribute('content')}/${one[0]}.md`, target: '_blank', rel: 'noopener noreferrer' }, one[1]), isHere(one) && h('span', { class: 'small soft' }, 'about this view')))),
    h('p', { class: 'small soft' }, 'Without a network, run ', h('code', null, 'murmur docs'), ' in a terminal.'));
}

const worksNow = ([, pressed, , when]) => (!when || Boolean(when())) && (prefs.letters || pressed.split(' ').some((press) => press.length > 1 || press === '?'));

function helpView() {
  const groups = [[HERE, `Here, in ${state.view}`], [EVERYWHERE, EVERYWHERE], [WRITING, WRITING]];
  return [
    overlayTitle('Help'),
    h('div', { class: 'scroll shortcuts', tabindex: 0, id: 'shortcuts' }, guidePart(), groups.map(([group, title]) => h('section', { key: group },
      h('h3', { class: 'heading' }, title),
      h('dl', null, KEYS.filter((one) => one[0] === group && worksNow(one)).map(([, pressed, what]) => h('div', null,
        h('dt', { class: 'line' }, pressed.split(' ').filter((press) => prefs.letters || press.length > 1 || press === '?').map((press) => keys(...partsOfPress(press)))),
        h('dd', null, what))))))),
    !prefs.letters && note('Single letters are off. Turn them on under Settings, Rarely needed.'),
  ];
}
