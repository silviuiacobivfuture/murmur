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
  const fact = (name, ...about) => h('div', { class: 'line fact' }, word(name, 'medium'), h('p', { class: 'grow' }, about));
  const total = used.limits.bytes === null ? '' : `, and at most ${size(used.limits.bytes)} in total`;
  return card({ key: 'storage' },
    h('div', { class: 'line wraps' }, h('div', { class: 'lines grow' },
      fact('History', `${plural(used.kept, 'message or clip', 'messages and clips')}, ${size(used.bytes)}`),
      fact('Keeps', keptText(used.limits), total),
      fact('Disk', `${size(used.disk_free)} free of ${size(used.disk_total)}`)),
    button('Change', () => openOverlay(limitsEdit(used.limits)), { blocked: blocked() })),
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
