// What the use of a tool changed in a file, line by line, and the fields of its input, as
// in the window's `work/change.rs`.

// Longer parts are not compared line by line. All of the old ones go, and all new ones come.
const MOST_COMPARED = 300;
// More lines of a change would make the page slow.
const MOST_CHANGED = 600;
const INPUTS = {
  Edit: ['file_path', 'new_string', 'old_string', 'replace_all'],
  Write: ['content', 'file_path'],
  send: ['files', 'next', 'reply_to', 'text', 'to', 'why'],
};

// What each field holds. Nothing if a value looks like a field itself, since nobody can
// tell then where it ends.
function fieldsOf(text, names) {
  const found = {};
  let last = null;
  for (const one of text.split('\n')) {
    const name = names.find((known) => one === `${known}:` || one.startsWith(`${known}: `));
    if (name) {
      if (found[name]) return null;
      // Longer values begin on the next line.
      last = found[name] = one.length > name.length + 1 ? [one.slice(name.length + 2)] : [];
    } else if (last) last.push(one);
  }
  return Object.fromEntries(Object.entries(found).map(([name, lines]) => [name, lines.join('\n')]));
}

// The words that an agent sent to another one.
const sentWords = ({ text }) => (fieldsOf(text, INPUTS.send)?.text || '').trim();

// `null` for other tools, and if only a part of the input is known.
function changeOf(entry) {
  if (entry.change === undefined || entry.changeParts !== entry.parts) Object.assign(entry, { change: readChange(entry), changeParts: entry.parts });
  return entry.change;
}

function readChange({ name, text, is_cut: isCut }) {
  const fields = !isCut && ['Edit', 'Write'].includes(name) && fieldsOf(text, INPUTS[name]);
  if (!fields) return null;
  const isWhole = name === 'Write';
  const [before, after] = isWhole ? ['', fields.content || ''] : [fields.old_string || '', fields.new_string || ''];
  if (before === after) return null;
  const all = [before, after].map((part_) => part_.replace(/\n$/, ''));
  const isLong = all.some((part_) => part_.split('\n').length > MOST_COMPARED);
  const marked = (part_, sign) => (part_ ? clean(part_).split('\n').map((one) => [sign, one]) : []);
  const lines = isLong ? [...marked(all[0], '-'), ...marked(all[1], '+')] : foldedDiff(...all);
  const count = (sign) => lines.filter(([how]) => how === sign).length;
  return { lines, added: count('+'), removed: count('-'), isWhole };
}

const changeWords = ({ added, removed, isWhole }) => (isWhole ? `, ${plural(added, 'line', 'lines')}` : `, +${added} −${removed}`);

const changeView = ({ lines }) => h('div', { key: 'change', class: 'well change', tabindex: 0 },
  diffLines(lines.slice(0, MOST_CHANGED), 'What changed'),
  lines.length > MOST_CHANGED && note('It goes on. The input below has all of it.'));
