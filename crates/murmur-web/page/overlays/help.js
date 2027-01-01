// The names of keys, as the help and the palette show them.

const KEY_NAMES = {
  arrowdown: '↓', arrowup: '↑', arrowleft: '←', arrowright: '→', ctrl: COMMAND, alt: 'Alt', shift: 'Shift', enter: 'Enter', escape: 'Esc', pagedown: 'Page Down', pageup: 'Page Up', f1: 'F1',
};
const labelOfKey = (key) => KEY_NAMES[key] || (/^1./.test(key) ? key : key.toUpperCase());
// `ctrl++` is Ctrl with +.
const partsOfPress = (press) => press.split(/\+(?!$)/).map(labelOfKey);

const worksNow = ([, pressed, , when]) => (!when || Boolean(when())) && (prefs.letters || pressed.split(' ').some((press) => press.length > 1 || press === '?'));
