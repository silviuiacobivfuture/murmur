// What is in a file: the page asks the computer, which reads it. Only pictures that are not
// sent yet are read here. A file is an attachment with its `hash`, or one that is given to
// a message, with its `file` and, once it is uploaded, its `id`. One of a room that is not
// shown has that as its `room`.

const MAX_VIEW = 32 * 1024 * 1024;
const MAX_LOCAL = 40e6;
// More than the computer gives. A picture that arrived comes as a copy, see `pictures.rs`.
const LONGEST = 4096;

const isGiven = (file) => Boolean(file.file);
const typeOf = (file) => (isGiven(file) ? file.file.type : file.media_type) || '';
const isLocal = (file) => isGiven(file) && /^image\/(png|jpeg|gif|webp|avif|bmp)$/.test(typeOf(file));
// The computer looks into the file before it sends it, so a wrong name does no harm.
const isPlayed = (file) => /^(audio|video)\//.test(typeOf(file)) || /\.(mp3|m4a|m4b|ogg|oga|opus|ogv|wav|flac|mp4|m4v|mov|webm|mkv)$/i.test(file.name);
const isVideo = (file) => typeOf(file).startsWith('video/') || /\.(mp4|m4v|mov|webm|mkv|ogv)$/i.test(file.name);
const placeOf = (file) => (isGiven(file) ? `upload/${file.id}` : hex(file.hash));

// The same words as `ViewError` in the crate murmur-view.
const SAVE_IT = 'save it instead, and open it in another program';
const UNREADABLE = { code: 'view.unreadable', message: 'this file cannot be shown', why: 'it is damaged, or has something that murmur does not know', fix: SAVE_IT };
const TOO_LARGE = { code: 'view.too_large', message: 'this file is too large to show', why: 'the limit is 32 MB', fix: SAVE_IT };
const UNPLAYED = { code: 'page.unplayed', message: 'this browser cannot play the file', why: 'it does not know the format, or the file is damaged', fix: SAVE_IT };
// What is not from the computer has no reason.
const asFailure = (failure) => (failure && failure.why ? failure : UNREADABLE);

async function ask(path, signal) {
  const response = await fetch(path, { cache: 'no-store', credentials: 'same-origin', signal }).catch(() => { throw OFFLINE; });
  if (response.status === 401) signOut();
  if (!response.ok) throw await response.json().catch(() => OFFLINE);
  return response;
}

const pictureOf = async (path, signal) => createImageBitmap(await (await ask(path, signal)).blob());

// A picture as the page may show it. Without one it can still be a file of another kind.
async function askPicture(file, signal) {
  try {
    return await pictureOf(apiPath(`picture/${hex(file.hash)}/${LONGEST}`, file.room), signal);
  } catch (failure) {
    throw failure.code === 'web.not_offered' ? UNREADABLE : asFailure(failure);
  }
}

// Resolves to what `/api/view` says, with the picture itself for a picture.
async function readFile(file, signal) {
  if (!file.size) return { kind: 'empty' };
  if (isLocal(file)) {
    if (file.size > MAX_LOCAL) throw TOO_LARGE;
    return { kind: 'picture', picture: await createImageBitmap(file.file) };
  }
  if (isPlayed(file)) return { kind: isVideo(file) ? 'video' : 'sound' };
  // Nothing is asked for a file that is refused, since the computer would copy it first.
  if (file.size > MAX_VIEW) throw TOO_LARGE;
  if (!isGiven(file) && /^image\/(?!svg)/.test(typeOf(file))) return { kind: 'picture', picture: await askPicture(file, signal) };
  const seen = await (await ask(apiPath(`view/${placeOf(file)}`, file.room), signal)).json();
  if (seen.kind === 'picture' && isGiven(file)) return { kind: 'picture', picture: await createImageBitmap(file.file) };
  return seen.kind === 'picture' ? { kind: 'picture', picture: await askPicture(file, signal) } : seen;
}

const askPage = (file, number, width, signal) => pictureOf(`${apiPath(`view/${placeOf(file)}/page/${number}`, file.room)}?width=${width}`, signal);

const OFFICE = { docx: 'Text of a Word file', xlsx: 'Text of an Excel file', pptx: 'Text of a PowerPoint file', odt: 'Text of a document', ods: 'Text of a spreadsheet', odp: 'Text of a presentation' };
const KINDS = { picture: 'Picture', pdf: 'PDF', markdown: 'Markdown', text: 'Text', table: 'Table', sound: 'Sound', video: 'Video' };
function kindOf(seen) {
  if (!seen) return 'File';
  if (seen.kind === 'office') return OFFICE[seen.format] || 'Text of a document';
  return seen.kind === 'code' ? `Code, ${seen.language}` : KINDS[seen.kind] || 'File';
}

function muchOf({ kind, picture, pages, rows }) {
  if (kind === 'picture') return `${picture.width} × ${picture.height}`;
  if (kind === 'pdf') return plural(pages.length, 'page', 'pages');
  return kind === 'table' ? plural(rows.length, 'row', 'rows') : null;
}

// The name of the new file. The one that was changed keeps its own.
function changedName(name, ending = null, page = null) {
  const [, start, end = ''] = /^(.+?)(\.[^.]{1,10})?$/s.exec(name) || [null, name || 'file'];
  const [, before, , count] = /^(.*?)( changed(?: (\d+))?)?$/s.exec(start);
  const isAgain = before !== start;
  return `${before}${page ? ` page ${page}` : ''} changed${isAgain ? ` ${Number(count || 1) + 1}` : ''}${ending || end}`;
}
