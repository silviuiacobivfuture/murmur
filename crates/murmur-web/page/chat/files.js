// Files of a message, large and without leaving the page, and pictures before they are sent.

// What a browser can show as text, and how much of it.
const READABLE = /^text\/|json|xml|yaml|toml|javascript|x-sh/;
const READ_NAMES = /\.(md|txt|log|csv|json|toml|ya?ml|rs|js|mjs|ts|tsx|py|go|java|c|h|cpp|css|html|sh|sql|diff|patch|ini|conf)$/i;
const MAX_READ = 300 * 1000;
const isReadable = (file) => !isPicture(file) && file.size > 0 && file.size <= MAX_READ && (READABLE.test(file.media_type) || READ_NAMES.test(file.name));

function openFile(file) {
  const overlay = { kind: 'file', file, text: null, failure: null, view: fileSheet };
  OVERLAY_FOCUS.file ||= () => 'file-save';
  OVERLAY_WIDTHS.file ||= 1000;
  openOverlay(overlay);
  if (isReadable(file)) readFile(overlay);
}

async function readFile(overlay) {
  Object.assign(overlay, { failure: null });
  try {
    const response = await fetch(apiPath(`file/${hex(overlay.file.hash)}`), { cache: 'no-store' }).catch(() => { throw OFFLINE; });
    if (!response.ok) throw await response.json().catch(() => OFFLINE);
    overlay.text = await response.text();
  } catch (failure) {
    overlay.failure = failure;
  }
  draw();
}

function fileSheet(overlay) {
  const { file, text, failure } = overlay;
  const picture = filePicture(file, 'whole');
  return [
    overlayTitle(oneLine(file.name, 120)),
    faint(size(file.size)),
    failure && [failureLines(failure), button('Try again', () => { readFile(overlay); draw(); })],
    isPicture(file) ? picture || note('This picture cannot be shown now. Its machine may be away. Save it instead, or try again later.')
      : text !== null ? h('pre', { class: 'sideways file-text', tabindex: 0 }, text) : !failure && note('Loading the file'),
    overlayButtons(button('Save', () => saveFile(file), { id: 'file-save', look: 'primary', icon: 'DOWNLOAD_SIMPLE', blocked: blocked() })),
  ];
}

// A small copy of a picture that is not sent yet. It never leaves the page.
const small = new WeakMap();
function chipPicture(file) {
  if (!file.file || !/^image\/(png|jpeg|gif|webp|avif|bmp)$/.test(file.file.type) || file.size > 40e6) return null;
  if (!small.has(file)) {
    const canvas = document.createElement('canvas');
    Object.assign(canvas, { width: 96, height: 96, className: 'chip-picture' });
    canvas.setAttribute('data-key', 'picture');
    canvas.setAttribute('data-kept', '');
    small.set(file, canvas);
    createImageBitmap(file.file).then((image) => {
      const side = Math.min(image.width, image.height);
      canvas.getContext('2d').drawImage(image, (image.width - side) / 2, (image.height - side) / 2, side, side, 0, 0, 96, 96);
      image.close();
    }).catch(() => canvas.remove());
  }
  return small.get(file);
}
