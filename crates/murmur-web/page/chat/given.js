// What the Human gives to a message before it is sent: pasted pictures, long texts and
// files. Each has a card that says what it is, or why it cannot be sent.
//
// `draft.note` is one line about the last thing that was given. It is gone with the next
// change.

const LONG_TEXT = 20000;
const MAX_IN_MESSAGE = 200000;
// The side of the small copy is twice what is seen, for sharp screens.
const MAX_SEEN = 2048;
const SHOWN = /^image\/(png|jpeg|gif|webp|avif|bmp)$/;
const MANY_FILES = 3;

const isText = (file) => READABLE.test(file.file.type) || READ_NAMES.test(file.name);
// A browser gives a picture that was copied without a file this name, and the time of now.
const isBarePicture = (file) => file.type.startsWith('image/') && /^(image|blob)(\.\w+)?$/i.test(file.name || 'image') && Date.now() - file.lastModified < 60000;

// The local time. A second one in the same second has a number.
function nameOf(draft, kind, ending) {
  const two = (number) => String(number).padStart(2, '0');
  const at = new Date();
  const day = [at.getFullYear(), two(at.getMonth() + 1), two(at.getDate())].join('-');
  const name = `${kind} ${day} ${[at.getHours(), at.getMinutes(), at.getSeconds()].map(two).join('.')}`;
  for (let number = 1; ; number += 1) {
    const full = `${name}${number > 1 ? ` ${number}` : ''}.${ending}`;
    if (!draft.files.some((file) => file.name === full)) return full;
  }
}

// What a browser says about a picture is its kind, such as `image/png`.
const endingOf = (type) => ({ 'image/jpeg': 'jpg', 'image/svg+xml': 'svg', 'image/x-icon': 'ico' }[type] || type.slice(6).replace(/\W.*/, '') || 'png');

// Takes what is pasted into the field. What is only text goes into it by itself.
function pasteInto(event, draft, change) {
  const { clipboardData: data } = event;
  const text = data.getData('text/plain');
  const files = [...data.files];
  // A program can offer a text and a picture of it. The text is meant then.
  const given = text && files.every(isBarePicture) ? [] : files;
  const isLong = !given.length && text.length > LONG_TEXT && [...text].length > LONG_TEXT;
  if (!given.length && !isLong) {
    if (!text && !files.length) {
      draft.note = { text: 'There is nothing on the clipboard that can be attached' };
      change();
    }
    return;
  }
  if (draft.sending || draft.edit) {
    // A long text can still become the words of a message that is changed.
    if (isLong && draft.edit && !draft.sending) return;
    event.preventDefault();
    draft.note = { text: 'The files of a sent message stay as they are' };
    change();
    return;
  }
  event.preventDefault();
  if (isLong) attachText(event.target, text, draft);
  else if (!refuseFolder(data.items)) {
    draft.note = null;
    const named = [];
    for (const file of given) {
      const so = { files: [...draft.files, ...named] };
      named.push(isBarePicture(file) ? new File([file], nameOf(so, 'Picture', endingOf(file.type)), { type: file.type, lastModified: file.lastModified }) : file);
    }
    const usables = usable(named);
    if (usables.length) addFiles(draft, usables);
  }
  change();
}

function attachText({ selectionStart: from, selectionEnd: to }, text, draft) {
  const [file] = usable([new File([text], nameOf(draft, 'Pasted text', 'txt'), { type: 'text/plain' })]);
  if (!file) return;
  draft.note = null;
  addFiles(draft, [file]);
  if (!draft.files.includes(file)) return;
  draft.note = {
    text: 'Your text is long, so it is attached as a file',
    put: [...text].length <= MAX_IN_MESSAGE && (() => {
      draft.files = draft.files.filter((other) => other !== file);
      dropUpload(file);
      draft.text = draft.text.slice(0, from) + text + draft.text.slice(to);
    }),
  };
}

// Finds out once what is in a file, and why it was not uploaded.
async function examine(file) {
  const { file: whole } = file;
  file.about = {};
  try {
    if (SHOWN.test(whole.type) && file.size <= 40e6) {
      const image = await createImageBitmap(whole);
      file.about = { width: image.width, height: image.height };
      image.close();
    } else if (isText(file) && file.size > 0 && file.size <= MAX_READ) {
      const text = await whole.text();
      file.about = { text, lines: text.split('\n').length - (text.endsWith('\n') ? 1 : 0) };
    }
  } catch {
    // It has no more about it than its size.
  }
  draw();
}

// The browser only says that an upload failed. Reading a little tells if the file is why.
async function findFault(file) {
  file.fault = 'It was not uploaded';
  try {
    await file.file.slice(0, 1).arrayBuffer();
  } catch (error) {
    file.fault = error.name === 'NotFoundError' ? 'It is not there any more' : 'murmur may not read it';
    draw();
  }
}

function aboutFile(file) {
  const { about = {}, size: bytes } = file;
  const much = size(bytes);
  const words = file.file.type.startsWith('image/') ? ['Picture', about.width && `${about.width} × ${about.height}`, much]
    : isText(file) ? ['Text', about.lines && plural(about.lines, 'line', 'lines'), much] : ['File', much];
  if (!file.id) words.push(`${Math.floor(file.share * 100)}%`);
  return words.filter(Boolean).join(', ');
}

function givenCard(file, remove, isBusy) {
  if (!file.about) examine(file);
  if (!file.failure) file.fault = null;
  else if (!file.fault) findFault(file);
  const name = oneLine(file.name, 80);
  const { about } = file;
  const picture = chipPicture(file);
  const can = about.width || about.text !== undefined;
  const state = (file.fault && h('span', { class: 'small bad', role: 'alert', 'data-tip': file.failure.message }, file.fault))
    || (file.size === 0 ? h('span', { class: 'small warn' }, 'This file is empty') : word(aboutFile(file), 'small soft'));
  const parts = [
    h('span', { key: 'mark', class: 'given-mark' }, picture || icon(isText(file) ? 'TEXT_T' : 'FILE', 20, 'soft')),
    h('span', { key: 'about', class: 'lines grow' }, word(name, 'medium', oneLine(file.name, 200)), state),
  ];
  return h('div', { key: `given ${givenKey(file)}`, class: 'line given-card' },
    can ? h('button', { key: 'open', type: 'button', class: 'line grow given-open', 'aria-label': `Open ${name}`, onclick: () => openGiven(file) }, parts)
      : h('div', { key: 'only', class: 'line grow given-open' }, parts),
    file.fault === 'It was not uploaded' && button('Try again', () => {
      uploadAgain([file]);
      draw();
    }, { small: true, blocked: isBusy && 'It is being sent' }),
    iconButton('X', `Remove ${name}`, () => remove([file]), { blocked: isBusy && 'It is being sent' }));
}

// The same card stays the same while others go.
const givenKeys = new WeakMap();
let lastKey = 0;
function givenKey(file) {
  if (!givenKeys.has(file)) givenKeys.set(file, lastKey += 1);
  return givenKeys.get(file);
}

// The cards and the line about the last thing. `change` notes what is left in the draft.
function givenView(draft, isBusy, change) {
  const { files, note: said } = draft;
  if (!files.length && !said) return null;
  const remove = (gone) => {
    gone.forEach(dropUpload);
    draft.files = draft.files.filter((file) => !gone.includes(file));
    draft.note = null;
    change();
  };
  return h('div', { key: 'given', class: 'given' },
    said && h('div', { key: 'note', class: 'line wraps given-note', role: 'status' }, h('span', { class: 'small soft' }, said.text),
      said.put && !isBusy && button('Put it in the message', () => {
        said.put();
        draft.note = null;
        change();
      }, { small: true })),
    files.length > MANY_FILES && h('div', { key: 'all', class: 'line given-all' },
      grow(word(`${files.length} files, ${size(files.reduce((sum, file) => sum + file.size, 0))}`, 'small soft')),
      button('Remove all', () => remove(files), { small: true, blocked: isBusy && 'It is being sent' })),
    h('div', { key: 'cards', class: 'given-cards' }, files.map((file) => givenCard(file, remove, isBusy))));
}

function openGiven(file) {
  const overlay = { kind: 'given', file, under: state.overlay, view: givenSheet };
  OVERLAY_FOCUS.given ||= () => 'given-close';
  OVERLAY_WIDTHS.given ||= 1000;
  openOverlay(overlay);
}

// The whole picture as the page has it. It never leaves the page.
function wholePicture(overlay) {
  if (!overlay.canvas) {
    const { file: { file, name } } = overlay;
    const canvas = h('canvas', { key: 'whole', class: 'given-whole', role: 'img', 'aria-label': `Picture ${oneLine(name, 80)}`, 'data-kept': true });
    overlay.canvas = canvas;
    createImageBitmap(file).then((image) => {
      const scale = Math.min(MAX_SEEN / Math.max(image.width, image.height), 1);
      Object.assign(canvas, { width: Math.max(Math.round(image.width * scale), 1), height: Math.max(Math.round(image.height * scale), 1) });
      canvas.getContext('2d').drawImage(image, 0, 0, canvas.width, canvas.height);
      image.close();
    }).catch(() => {});
  }
  return overlay.canvas;
}

function givenSheet(overlay) {
  const { file } = overlay;
  return [
    overlayTitle(oneLine(file.name, 120)),
    faint(aboutFile(file)),
    file.about.width ? wholePicture(overlay) : h('pre', { class: 'sideways file-text', tabindex: 0 }, file.about.text),
    h('div', { class: 'line ends' }, button('Close', closeOverlay, { id: 'given-close' })),
  ];
}
