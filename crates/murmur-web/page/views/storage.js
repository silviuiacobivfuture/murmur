// How much history the computer keeps, as part of the settings.

let storageFailure = null;

async function loadStorage() {
  try {
    state.storage = await call('storage');
    storageFailure = null;
  } catch (failure) {
    storageFailure = failure;
  }
  draw();
}

const keptText = ({ messages, clips: kept }) => {
  const newest = (limit, what) => (limit === null ? `all ${what}` : `the newest ${limit} ${what}`);
  return `${newest(messages, 'messages')} per agent and ${newest(kept, 'clips')}`;
};

function storageSettings() {
  const used = state.storage;
  if (!used) {
    return card({ key: 'storage' }, storageFailure
      ? [failureLines(storageFailure), line(button('Try again', loadStorage))] : note('Loading'));
  }
  const change = (name, edit) => button('Change', () => openOverlay(edit), { blocked: blocked(), 'aria-label': `Change the limits for ${name}` });
  const fact = (name, about, more, edit) => [
    h('div', { key: name, class: 'line tall-line' }, grow(word(name, 'medium'), faint(about)), edit && change(name, edit)),
    more && note(more)];
  const rule = (name) => h('div', { key: `line ${name}`, class: 'divider' });
  const total = used.limits.bytes === null ? '' : `, and at most ${size(used.limits.bytes)} in total`;
  return card({ key: 'storage' },
    fact('History', `${plural(used.kept, 'message or clip', 'messages and clips')}, ${size(used.bytes)}`,
      `Keeps ${keptText(used.limits)}${total}`, limitsEdit(used.limits)),
    rule('history'),
    fact('Files', `${size(used.received)} of ${size(used.files.space)} from other machines`, used.files.automatic
      ? `Come by themselves up to ${size(used.files.automatic)} each` : 'Come only when you ask for them', spaceEdit(used.files)),
    rule('files'),
    fact('Disk', `${size(used.disk_free)} free of ${size(used.disk_total)}`),
    note('The last 8 days and open messages are always kept.'));
}

const limitsEdit = (limits) => ({
  kind: 'limits', old: limits, messages: `${limits.messages ?? ''}`, clips: `${limits.clips ?? ''}`,
});

// An empty field means all. Undefined if it is not a number.
function limitOf(text) {
  if (!text.trim()) return null;
  const limit = Number(text);
  return /^\s*\d+\s*$/.test(text) && limit < 2 ** 32 ? limit : undefined;
}

function limitsView(overlay) {
  const { old } = overlay;
  const messages = limitOf(overlay.messages);
  const kept = limitOf(overlay.clips);
  const wrong = messages === undefined || kept === undefined;
  const isLess = (now, before) => now !== null && now !== undefined && (before === null || now < before);
  const less = isLess(messages, old.messages) || isLess(kept, old.clips);
  const same = messages === old.messages && kept === old.clips;
  const reason = blocked() || (wrong ? 'Enter whole numbers' : (same ? 'Nothing was changed' : null));
  overlay.submit = () => {
    if (reason) return;
    state.overlay = null;
    act({ kind: 'limits', path: 'limits', body: { messages, clips: kept, bytes: old.bytes } });
  };
  const limit = (id, label, name) => h('label', { key: id, class: 'line limit' }, h('span', null, label),
    field(id, 'All', overlay[name], (value) => { overlay[name] = value; }, { inputmode: 'numeric', 'aria-label': `${label}, empty for all` }));
  return [
    overlayTitle('Change what is kept'),
    note(`${thisMachine()} deletes older history beyond these numbers. An empty field keeps all of it.`),
    limit('limit-messages', 'Newest messages per agent', 'messages'),
    limit('limit-clips', 'Newest clips', 'clips'),
    wrong && h('p', { key: 'wrong', class: 'small warn', role: 'alert' }, 'Enter whole numbers'),
    less && h('p', { key: 'less', class: 'small warn' }, 'This is less than now, so older history is deleted. It cannot be undone.'),
    overlayButtons(button(less ? 'Delete older history' : 'Change', overlay.submit, { look: less ? 'danger' : 'primary', blocked: reason })),
  ];
}

const MB = 1e6;
const GB = 1e9;
const spaceEdit = (files) => ({
  kind: 'space', old: files, space: `${+(files.space / GB).toFixed(2)}`, automatic: `${+(files.automatic / MB).toFixed(2)}`,
});

// Undefined if it is not a number. More than a million GB is a slip.
function bytesOf(text, unit) {
  const number = Number(text.trim().replace(',', '.') || NaN);
  const bytes = Math.round(number * unit);
  return bytes >= 0 && bytes < 1e15 ? bytes : undefined;
}

function spaceView(overlay) {
  const { old } = overlay;
  const space = bytesOf(overlay.space, GB);
  const automatic = bytesOf(overlay.automatic, MB);
  const wrong = space === undefined || automatic === undefined;
  const less = !wrong && space < old.space;
  const same = space === old.space && automatic === old.automatic;
  const reason = blocked() || (wrong ? 'Enter numbers' : (same ? 'Nothing was changed' : null));
  overlay.submit = () => {
    if (reason) return;
    state.overlay = null;
    act({ kind: 'space', path: 'space', body: { space, automatic } });
  };
  const limit = (id, label, name) => h('label', { key: id, class: 'line limit' }, h('span', null, label),
    field(id, '0', overlay[name], (value) => { overlay[name] = value; }, { inputmode: 'decimal', 'aria-label': label }));
  return [
    overlayTitle('Change the limits for files'),
    note(`If the space is full, ${thisMachine()} deletes the oldest files from other machines. Files larger than the second number come when you ask for them. 0 means all of them.`),
    limit('limit-space', 'Space for files, in GB', 'space'),
    limit('limit-automatic', 'Largest file that comes by itself, in MB', 'automatic'),
    wrong && h('p', { key: 'wrong', class: 'small warn', role: 'alert' }, 'Enter numbers'),
    less && h('p', { key: 'less', class: 'small warn' }, 'This is less than now, so older files from other machines are deleted.'),
    overlayButtons(button(less ? 'Delete older files' : 'Change', overlay.submit, { look: less ? 'danger' : 'primary', blocked: reason })),
  ];
}
