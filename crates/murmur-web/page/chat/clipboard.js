// Everything that was put on the shared clipboard.

const CLIP_HEIGHT = 54;
// Longer texts are cut in the preview. Copying always takes all of it.
const PREVIEW = 20000;

// A long text arrives cut, and then has a mark made from all of it.
const contentsOf = (item) => item.mark || JSON.stringify(item.event);
const repeats = (newer, older) => newer.machine === older.machine
  && (newer.other_human || null) === (older.other_human || null) && contentsOf(newer) === contentsOf(older);

function findClips() {
  const wanted = `${log.version} ${clips.query}`;
  if (clips.foundFor !== wanted) {
    clips.foundFor = wanted;
    // The same clip again is one line, with the time of the newest.
    const once = sorted.clips.filter((item, place) => !place || !repeats(sorted.clips[place - 1], item));
    clips.found = clips.query.trim() ? once.filter((item) =>
      contains(clips.query, item.machine, ...clipTexts(item))) : once;
  }
  if (!clips.found.some((item) => item.key === clips.selected)) {
    clips.selected = clips.found.length ? clips.found[0].key : null;
  }
  return clips.found;
}

// A text that was copied with other things is a part with this type. Its name is its first line.
const isTextPart = (file) => file.media_type === 'text/x-murmur-clip';
const nameOfPart = (file) => (isTextPart(file) ? file.name.replace(/\.txt$/, '') : file.name);
const countParts = (files) => {
  const texts = files.filter(isTextPart).length;
  return [texts && plural(texts, 'text', 'texts'), files.length > texts && plural(files.length - texts, 'file', 'files')].filter(Boolean).join(' and ');
};
// What the next paste gives. Older clips are only kept.
const isLastClip = (item) => item === sorted.clips.find((one) => !one.other_human);
const uncopy = (body, name) => act({ kind: 'uncopy', name, path: 'asks/clip', body });
const clearClip = () => button('Clear', () => uncopy({ ask: 'clear' }), { id: 'clip-clear', icon: 'TRASH', blocked: blocked(), tip: 'Empty the shared clipboard. The history stays' });
const removePart = (file) => iconButton('TRASH', `Remove ${oneLine(nameOfPart(file), 80)}`, () => uncopy({ ask: 'remove', hash: file.hash }, oneLine(nameOfPart(file), 80)), { small: true, blocked: blocked() });

const clipTexts = ({ event }) => (event.clip_files ? event.clip_files.map((file) => file.name) : [event.clip_text]);
const selectedClip = () => clips.found.find((item) => item.key === clips.selected);

function clipboardView() {
  const found = findClips();
  const searching = clips.query.trim();
  const count = searching ? plural(found.length, 'match', 'matches') : plural(found.length, 'item', 'items');
  // A search covers everything, and a short list is filled up.
  if (searching || found.length < 30) loadOlder();
  const split = isSplit();
  const about = latePart(ways, 'streamHere');
  return [
    header('Clipboard', `${count}${hasOlder() ? '+' : ''}`),
    parts('Clipboard'),
    uploadLine(),
    pasteCard(),
    about && note(about),
    line(field('clip-search', 'Search text, file names and machines', clips.query, (value) => { clips.query = value; }, {
      icon: 'MAGNIFYING_GLASS',
      onkeydown: (event) => { if (event.key === 'Enter' && !event.isComposing) copyClip(); },
    }), button('Share a text', () => withScript(ways, ({ openText: open }) => open()), {
      icon: 'TEXT_T', blocked: blocked(), bareIcon: isPhone(), tip: 'Put a text on the clipboard of all your machines',
    }), button('Share files', () => pickFiles(shareFiles), {
      icon: 'PAPERCLIP', blocked: blocked(), bareIcon: isPhone(), tip: 'Put files on the shared clipboard',
    })),
    found.length
      ? h('div', { key: 'clips', class: `clips ${split ? 'beside' : 'below'}` },
        longList('clips', CLIP_HEIGHT, found, clipRow), clipPreview(selectedClip()))
      : noClips(searching),
  ];
}

function noClips(searching) {
  if (!log.loaded) return waitFor('Loading the clipboard history');
  if (hasOlder() && !log.failure) return waitFor('Searching older items');
  return searching
    ? empty('MAGNIFYING_GLASS', 'Nothing matches', 'Try fewer or other words. The search covers text, file names and machine names.')
    : empty('CLIPBOARD_TEXT', 'Nothing on the shared clipboard yet',
      `Press Share a text here. Or copy something on a computer with murmur, and ${howToCopy()}. What you send stays here, and you can copy it again.`);
}

// With the keys of the machine that serves this page, if it has some.
function howToCopy() {
  const pressed = latePart(ways, 'keysFor', 'copy');
  return pressed ? `press ${pressed} on ${thisMachine()}` : 'press its keys for copy';
}

function clipRow(item, css) {
  const select = () => {
    clips.selected = item.key;
    draw();
  };
  const place = clips.found.indexOf(item);
  if (place > clips.found.length - 20) loadOlder();
  const name = clipSummary(item);
  return row({ key: item.key, height: CLIP_HEIGHT - 2, selected: clips.selected === item.key, name, css, onfocus: select }, select,
    (item.event.clip_files && item.event.clip_files[0] && filePicture(item.event.clip_files[0], 'tiny'))
      || icon(item.event.clip_files && !item.event.clip_files.every(isTextPart) ? 'FILES' : 'TEXT_T', 18),
    h('span', { class: 'lines grow' }, word(name),
      faint(`${item.machine} · ${when(item.timestamp.millis)}`)));
}

function clipSummary({ event }) {
  if (!event.clip_files) return oneLine(event.clip_text, 120) || '(only spaces)';
  const [first, ...rest] = event.clip_files;
  if (!first) return '(cleared)';
  if (event.clip_files.some(isTextPart) && rest.length) return `${countParts(event.clip_files)}: ${oneLine(nameOfPart(first), 80)}`;
  return rest.length ? `${oneLine(first.name, 100)} and ${rest.length} more` : oneLine(nameOfPart(first), 120);
}

// While searching, the arrow keys move the selection and Enter copies it.
function stepClip(by) {
  const place = clips.found.findIndex((item) => item.key === clips.selected);
  const next = Math.max(place + by, 0);
  if (!clips.found[next]) return;
  clips.selected = clips.found[next].key;
  reveal('clips', next * CLIP_HEIGHT, CLIP_HEIGHT);
  draw();
}

// Returns whether there was a text to copy.
function copyClip() {
  let item = selectedClip();
  if (!item || item.event.clip_text === undefined) return false;
  const copy = () => copyText(log.items.get(item.key).event.clip_text, 'Copied to your clipboard');
  if (!item.cut) copy();
  else {
    loadWhole(item.key).then(() => {
      item = log.items.get(item.key);
      if (item && !item.cut) copy();
    });
  }
  return true;
}

function clipPreview(item) {
  const origin = faint(`From ${item.machine}, ${exact(item.timestamp.millis)}`);
  const files = item.event.clip_files;
  if (files) {
    if (!files.length) return block({ key: item.key, class: 'preview' }, origin, note('The shared clipboard was cleared here.'));
    const isLast = isLastClip(item);
    return block({ key: item.key, class: 'preview' }, isLast ? line(clearClip(), origin) : origin,
      isLast && faint(`The next paste gives ${countParts(files)}`),
      faint('Files are saved by your browser, usually to Downloads'),
      h('div', { class: 'scroll' }, files.map((file, index) => [
        fileView(file, () => openFiles(files, index), isLast && removePart(file)),
      ])));
  }
  // Loaded ahead, because browsers allow copying only right after a click.
  if (item.cut && !item.broken) loadWhole(item.key);
  const [body, cut] = excerpt(item.event.clip_text, PREVIEW);
  return block({ key: item.key, class: 'preview' },
    line(button('Copy', copyClip, { icon: 'COPY', look: 'primary', tip: `${COMMAND}+C, or Enter while searching` }), isLastClip(item) && clearClip(), origin),
    h('div', { class: 'scroll', tabindex: 0, 'aria-label': 'The copied text' }, h('pre', null, body),
      (cut || item.cut) && note('Only the start is shown. Copy takes the whole text.')));
}

Object.assign(CARD_TEXTS, {
  uncopy: [() => 'The shared clipboard is unchanged', ({ name }) => (name ? `Removed ${name}` : 'The shared clipboard is empty')],
});
