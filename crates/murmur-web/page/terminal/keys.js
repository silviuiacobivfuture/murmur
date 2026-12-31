// What a key sends to a terminal.

const NAMED = { Enter: '\r', Backspace: '\x7f', Tab: '\t', Escape: '\x1b' };
const LETTERED = { ArrowUp: 'A', ArrowDown: 'B', ArrowRight: 'C', ArrowLeft: 'D', Home: 'H', End: 'F', F1: 'P', F2: 'Q', F3: 'R', F4: 'S' };
const NUMBERED = { Insert: 2, Delete: 3, PageUp: 5, PageDown: 6, F5: 15, F6: 17, F7: 18, F8: 19, F9: 20, F10: 21, F11: 23, F12: 24 };

// The letter with Ctrl: Ctrl+C is 3, and so on.
function controlled(key) {
  const code = key.toUpperCase().charCodeAt(0);
  if (code >= 0x40 && code < 0x60) return String.fromCharCode(code - 0x40);
  return { ' ': '\0', '/': '\x1f', '-': '\x1f', 2: '\0', 3: '\x1b', 4: '\x1c', 5: '\x1d', 6: '\x1e', 7: '\x1f', 8: '\x7f' }[key] ?? null;
}

// The text for a key, or null for one that is not for the terminal. `arrows` is the
// mode in which programs want other arrows.
function keyText({ key, ctrlKey: ctrl, altKey: alt, shiftKey: shift, metaKey: meta }, arrows = false) {
  if (meta) return null;
  const held = 1 + (shift ? 1 : 0) + (alt ? 2 : 0) + (ctrl ? 4 : 0);
  if (key === 'Tab' && shift) return '\x1b[Z';
  if (Object.hasOwn(NAMED, key)) return (alt ? '\x1b' : '') + (ctrl && key === 'Backspace' ? '\b' : NAMED[key]);
  if (Object.hasOwn(LETTERED, key)) {
    if (held > 1) return `\x1b[1;${held}${LETTERED[key]}`;
    return (arrows || /^F\d/.test(key) ? '\x1bO' : '\x1b[') + LETTERED[key];
  }
  if (Object.hasOwn(NUMBERED, key)) return `\x1b[${NUMBERED[key]}${held > 1 ? `;${held}` : ''}~`;
  if ([...key].length !== 1) return null;
  // On many keyboards both together write a letter, such as @.
  if (ctrl && alt) return key;
  if (ctrl) return controlled(key);
  return (alt ? '\x1b' : '') + key;
}

// What was copied elsewhere. Without the mark for its end, which could end it early and
// let the rest count as typed.
function pasted(text, isMarked) {
  const plain = text.replace(/\r?\n/g, '\r').replace(/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f\x80-\x9f]/g, '');
  return isMarked ? `\x1b[200~${plain}\x1b[201~` : plain;
}
