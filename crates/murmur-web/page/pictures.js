// Small copies of pictures in place of file names.

// Pixels of the longer side: in lists, and everywhere else.
const TINY = 144;
const LARGE_SIDE = 960;
// A machine that has the file may be back by then.
const PICTURE_RETRY = 30000;
const MAX_PICTURES = 60;

const isPicture = (file) => file.media_type.startsWith('image/');
const noPicture = new Map();
// Loaded ones, because the browser is told not to store what it shows.
const loadedPictures = new Map();

// Nothing if the file cannot be shown. The address is set once it is on the
// page: elements are made for every update, and each would load it again.
function pictureView(hash, name, look, room) {
  const address = `${hex(hash)}/${look === 'tiny' ? TINY : LARGE_SIDE}`;
  if (Date.now() - (noPicture.get(address) || 0) < PICTURE_RETRY) return null;
  return h('img', {
    key: `picture ${address}`, class: `picture ${look}`, 'data-picture': address, 'data-room': room,
    alt: `Picture ${oneLine(name, 80)}`, decoding: 'async',
  });
}

const filePicture = (file, look) => (isPicture(file) ? pictureView(file.hash, file.name, look, file.room) : null);

function loadPictures() {
  for (const image of document.querySelectorAll('img[data-picture]:not([src])')) {
    const address = image.getAttribute('data-picture');
    const known = loadedPictures.get(address);
    if (known && !known.isConnected) {
      for (const { name, value } of [...image.attributes]) known.setAttribute(name, value);
      image.replaceWith(known);
      // The one used last goes last.
      loadedPictures.delete(address);
      loadedPictures.set(address, known);
      continue;
    }
    image.addEventListener('error', () => {
      noPicture.set(address, Date.now());
      loadedPictures.delete(address);
      draw();
    }, { once: true });
    loadedPictures.set(address, image);
    image.addEventListener('load', stayAtEnd, { once: true });
    image.src = apiPath(`picture/${address}`, image.getAttribute('data-room') || undefined);
    if (loadedPictures.size > MAX_PICTURES) loadedPictures.delete(loadedPictures.keys().next().value);
  }
}
