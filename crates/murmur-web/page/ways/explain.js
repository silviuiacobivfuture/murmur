// The longer entry about an error, which `murmur explain` shows in a terminal.

// By code: the entry, null if there is none, or undefined until it is asked for.
const entries = new Map();
const opened = new Set();

async function askEntry(code) {
  entries.set(code, undefined);
  try {
    entries.set(code, await call('explain', { code }));
  } catch {
    // Without it the error still says what is known. Later it is asked for again.
    entries.set(code, null);
    setTimeout(() => entries.delete(code), 30000);
  }
  draw();
}

// Below an error. Without an entry there is no button.
function explainPart(code) {
  if (!entries.has(code)) askEntry(code);
  const entry = entries.get(code);
  if (!entry) return null;
  const isOpen = opened.has(code);
  return h('div', { key: `entry ${code}`, class: 'lines' },
    line(button(isOpen ? 'Less about this' : 'More about this', () => {
      if (!opened.delete(code)) opened.add(code);
      draw();
    }, { id: `explain-${code}`, look: 'bare', small: true, icon: 'CARET_RIGHT', 'aria-expanded': String(isOpen) })),
    isOpen && [note(entry.meaning), h('ol', { class: 'steps-to-do' }, entry.steps.map((step) => h('li', { key: step }, note(step))))]);
}
