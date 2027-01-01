// The list of keys that do something now, after the pages of the guide. `KEYS` in keys.js says when that is.

const KEY_NAMES = {
  arrowdown: '↓', arrowup: '↑', arrowleft: '←', arrowright: '→', ctrl: COMMAND, alt: 'Alt', shift: 'Shift', enter: 'Enter', escape: 'Esc', pagedown: 'Page Down', pageup: 'Page Up', f1: 'F1',
};
const labelOfKey = (key) => KEY_NAMES[key] || (/^1./.test(key) ? key : key.toUpperCase());
// `ctrl++` is Ctrl with +.
const partsOfPress = (press) => press.split(/\+(?!$)/).map(labelOfKey);

const worksNow = ([, pressed, , when]) => (!when || Boolean(when())) && (prefs.letters || pressed.split(' ').some((press) => press.length > 1 || press === '?'));

function helpView() {
  const groups = [[HERE, `Here, in ${nameOfView(state.view)}`], [EVERYWHERE, EVERYWHERE], [WRITING, WRITING]];
  return [
    overlayTitle('Help'),
    h('div', { class: 'scroll shortcuts', tabindex: 0, id: 'shortcuts' }, h('div', null, latePart(seekScript, 'guide'), groups.map(([group, title]) => h('section', { key: group },
      h('h3', { class: 'heading' }, title),
      h('dl', null, KEYS.filter((one) => one[0] === group && worksNow(one)).map(([, pressed, what]) => h('div', null,
        h('dt', { class: 'line' }, pressed.split(' ').filter((press) => prefs.letters || press.length > 1 || press === '?').map((press) => keys(...partsOfPress(press)))),
        h('dd', null, what)))))))),
    !prefs.letters && note('Single letters are off. Turn them on under Settings, Rarely needed.'),
  ];
}
