// Opens the files of a message, and shows small pictures of those that are not sent yet.

// What a browser can read as text, and how much of it for a card.
const READABLE = /^text\/|json|xml|yaml|toml|javascript|x-sh/;
const READ_NAMES = /\.(md|txt|log|csv|json|toml|ya?ml|rs|js|mjs|ts|tsx|py|go|java|c|h|cpp|css|html|sh|sql|diff|patch|ini|conf)$/i;
const MAX_READ = 300 * 1000;

// Opens a file of a message. One that is changed there goes into an answer to it.
const openFileOf = (who, entry, at) => openFiles(entry.message.attachments, at, who && {
  word: 'Attach to answer',
  whyNot: () => (draftFor(who).sending ? 'Your last message is being sent' : null),
  attach: (files) => {
    replyTo(who, entry);
    addFiles(draftFor(who), files);
    draw();
  },
});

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
