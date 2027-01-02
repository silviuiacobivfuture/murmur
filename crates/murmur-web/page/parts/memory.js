// The files with instructions that Claude Code reads at its start, such as CLAUDE.md. What
// somebody typed is never lost: it stays until it is saved, also when the sheet closes.

const MEMORY_NOTE = 'Claude Code reads these files at its start. They tell it how you want it to work.';
// As `MemoryFile` in murmur-proto.
const MEMORY_FILES = {
  all: ['CLAUDE.md for all folders', 'Each Claude of yours on that machine reads it.'],
  project: ['CLAUDE.md of this folder', 'Everybody who has the project can read it.'],
  inside: ['.claude/CLAUDE.md of this folder', 'Everybody who has the project can read it.'],
  local: ['CLAUDE.local.md of this folder', 'Only for you, in this folder.'],
};
const MAX_MEMORY = 256 * 1024;

// By the room, the agent and the file: { typed, over }, with the mark of the file that it was
// written for. Only what differs from the file.
const memoryTexts = new Map();
const memoryKey = ({ seat }, file) => `${seat.key} ${file}`;
// The machine keeps the ends of lines that the file has.
const plainLines = (text) => text.replaceAll('\r\n', '\n');

function memoryList(sheet) {
  const why = blocked() || offOf(sheet.seat) || (sheet.waiting && WAITS);
  const files = sheet.found.memory.filter(({ file }) => MEMORY_FILES[file]);
  return [
    h('div', { key: 'note' }, note(files.length ? MEMORY_NOTE : 'An older murmur runs there. Update it to see these files.')),
    h('div', { key: 'list', class: 'lines server-list' }, files.map(({ file, path, bytes }) => {
      const [title, about] = MEMORY_FILES[file];
      const isThere = bytes !== undefined;
      const label = isThere ? 'Open' : 'Write it';
      return h('div', { key: file, class: 'well server', role: 'group', 'aria-label': title },
        word(title, 'medium'), h('p', { class: 'small soft' }, about), h('p', { class: 'small' }, h('code', null, oneLine(path, 400))),
        h('p', { class: 'small soft' }, isThere ? size(bytes) : 'There is no such file', memoryTexts.has(memoryKey(sheet, file)) && ' · Your text is not saved'),
        line(button(label, () => openMemory(sheet, file), { icon: 'PENCIL_SIMPLE', small: true, blocked: why, 'aria-label': `${label}: ${title}` })));
    })),
  ];
}

function openMemory(sheet, file) {
  const kept = memoryTexts.get(memoryKey(sheet, file));
  Object.assign(sheet, { done: '', failure: null, writing: { file, typed: kept ? kept.typed : '', isKept: Boolean(kept), seen: kept && kept.over, there: null, isNew: false } });
  readMemory(sheet);
}

async function readMemory(sheet) {
  const { writing } = sheet;
  const found = await askParts(sheet, { ask: 'memory', agent: agentOf(sheet), file: writing.file });
  if (!found) return;
  const isFirst = !writing.there;
  if (isFirst && !writing.isKept) Object.assign(writing, { typed: plainLines(found.text), seen: found.mark });
  // Somebody changed the file after this text was begun.
  Object.assign(writing, { there: found, isNew: writing.isNew || writing.seen !== found.mark });
  draw();
}

function memoryForm(sheet) {
  const { writing, waiting, failure } = sheet;
  const { file, typed, there, isNew, isKept } = writing;
  const [title, about] = MEMORY_FILES[file];
  const back = button('Back', () => { Object.assign(sheet, { writing: null, failure: null }); draw(); }, { id: 'memory-back' });
  if (!there) return [waiting && note('Asking its machine'), h('div', { key: 'answers', class: 'line ends' }, back)];
  const key = memoryKey(sheet, file);
  const isChanged = plainLines(there.text) !== typed;
  const write = (text) => {
    writing.typed = text;
    if (plainLines(there.text) === text) memoryTexts.delete(key);
    else memoryTexts.set(key, { typed: text, over: writing.seen });
    draw();
  };
  const why = blocked() || offOf(sheet.seat) || (waiting && WAITS) || (!isChanged && 'Nothing changed yet') || (new TextEncoder().encode(typed).length > MAX_MEMORY && 'It is longer than 256 kilobytes');
  return [
    h('div', { key: 'about', class: 'lines' }, note(about), h('p', { class: 'small' }, h('code', null, oneLine(there.path, 400)))),
    !there.mark && note('There is no such file yet. It is made when you save it.'),
    isKept && h('p', { key: 'kept', class: 'line top small soft', role: 'status' }, icon('CLOCK', 14), h('span', null, 'This is your text from before. It is not saved yet.')),
    h('label', { key: 'text', class: 'checked' }, h('span', { class: 'small medium' }, title),
      h('span', { class: 'well field long-field' }, h('textarea', { id: 'memory-text', class: 'memory-text', rows: 14, value: typed, spellcheck: 'false', oninput: (event) => write(event.target.value) }))),
    failure && failure.code === 'parts.outdated' && line(button('Show what is there now', () => readMemory(sheet), { icon: 'EYE', small: true })),
    isNew && h('div', { key: 'there', class: 'lines' }, h('p', { class: 'line top warn' }, icon('WARNING', 16, 'own'), h('span', null, 'This is in the file now. Put what you need of it into your text. Your text takes its place when you save.')),
      h('div', { class: 'well said' }, h('pre', { 'aria-label': 'What is in the file now' }, there.text))),
    isChanged && line(button('Throw away my changes', () => { Object.assign(writing, { isKept: false, isNew: false, seen: there.mark }); write(plainLines(there.text)); }, { icon: 'TRASH', small: true })),
    h('div', { key: 'answers', class: 'line ends' }, back,
      button('Go on', () => changePart(sheet, { put_memory: { file, text: typed, over: there.mark ?? null } }), { id: 'memory-save', look: 'primary', blocked: why })),
  ];
}
