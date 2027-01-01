// A picture, and the pages of a PDF below each other.

const canvasOf = (picture, kind = '') => {
  const canvas = h('canvas', { class: kind });
  Object.assign(canvas, { width: picture.width, height: picture.height });
  canvas.getContext('2d').drawImage(picture, 0, 0);
  return canvas;
};

function pictureContent({ picture }, file) {
  const canvas = canvasOf(picture);
  Object.entries({ role: 'img', 'aria-label': `Picture ${oneLine(file.name, 80)}` }).forEach(([name, value]) => canvas.setAttribute(name, value));
  const inside = h('div', { class: 'viewer-sheet' }, canvas);
  const element = stageOf('of-picture', 'Picture', inside);
  const { width, height } = picture;
  const zoom = zoomOf(element, inside, [{ width, height, box: canvas }], (across, down) => Math.min(across / width, down / height, 1), draw);
  holdToMove(element);
  return {
    element, zoom,
    edit: async () => drawEditor(canvas, file, changedName(file.name, /\.jpe?g$/i.test(file.name) ? null : '.png')),
    end: () => { zoom.end(); picture.close(); },
  };
}

// As many as the computer makes at once. It makes the others wait.
const ASKED_AT_ONCE = 2;
const WIDEST_PAGE = 2400;
const EDITED_PAGE = 2000;
// A point is 1/72 of an inch, and a pixel of a page 1/96.
const POINT = 96 / 72;

function pagesContent({ pages: sizes }, file) {
  const pages = sizes.map(([width, height], index) => ({
    number: index + 1, width: width * POINT, height: height * POINT, drawn: 0, isNear: false, stop: null, failure: null, tries: 0,
    box: h('div', { class: 'viewer-page', role: 'img', 'aria-label': `Page ${index + 1}` }),
  }));
  const inside = h('div', { class: 'viewer-sheet' }, pages.map(({ box }) => box));
  const element = stageOf('of-pages', 'Pages', inside);
  const widest = Math.max(...pages.map(({ width }) => width));
  let current = 1;
  let isOver = false;
  let waits = null;

  const wantedWidth = ({ width }) => Math.min(Math.ceil((width * zoom.now() * (window.devicePixelRatio || 1)) / 200) * 200, WIDEST_PAGE);
  const needs = (page) => page.isNear && !page.stop && !page.failure && page.drawn < wantedWidth(page);
  const tend = () => {
    if (isOver) return;
    const near = pages.filter(needs).sort((one, other) => Math.abs(one.number - current) - Math.abs(other.number - current));
    for (const page of near.slice(0, Math.max(ASKED_AT_ONCE - pages.filter(({ stop }) => stop).length, 0))) load(page);
  };
  async function load(page) {
    const width = wantedWidth(page);
    page.stop = new AbortController();
    try {
      const picture = await askPage(file, page.number, width, page.stop.signal);
      if (page.isNear && !isOver) page.box.replaceChildren(canvasOf(picture));
      if (page.isNear) page.drawn = width;
      picture.close();
    } catch (failure) {
      if (!page.stop.signal.aborted) failed(page, asFailure(failure));
    }
    page.stop = null;
    tend();
  }
  function failed(page, failure) {
    page.tries += 1;
    page.failure = failure;
    const again = () => {
      page.failure = null;
      page.box.replaceChildren();
      tend();
    };
    // Others look at files too. Their turn ends soon.
    if (failure.code === 'web.busy' && page.tries < 4) setTimeout(again, 1500);
    else if (!page.drawn) page.box.replaceChildren(h('div', { class: 'viewer-lost' }, failureLines(failure), button('Try again', again)));
  }

  const watch = new IntersectionObserver((seen) => {
    for (const { target, isIntersecting } of seen) {
      const page = pages.find(({ box }) => box === target);
      page.isNear = isIntersecting;
      // What is far away takes no memory, and the computer need not draw it.
      if (isIntersecting) continue;
      if (page.stop) page.stop.abort();
      Object.assign(page, { drawn: 0, failure: null, tries: 0 });
      page.box.replaceChildren();
    }
    tend();
  }, { root: element, rootMargin: '60% 0px' });
  const findCurrent = () => {
    const middle = element.getBoundingClientRect().top + element.clientHeight / 2;
    const found = pages.find(({ box }) => box.getBoundingClientRect().bottom >= middle) || pages.at(-1);
    if (found.number === current) return;
    current = found.number;
    draw();
  };
  element.addEventListener('scroll', findCurrent, { passive: true });
  // Sharper pages are asked for once the size stays.
  const zoom = zoomOf(element, inside, pages, (across) => Math.min(across - 32, 960) / widest, () => {
    clearTimeout(waits);
    waits = setTimeout(tend, 250);
    draw();
  });
  holdToMove(element);
  pages.forEach(({ box }) => watch.observe(box));
  return {
    element, zoom,
    place: () => `${current} of ${pages.length}`,
    edit: async () => {
      const number = current;
      const picture = await askPage(file, number, EDITED_PAGE);
      return drawEditor(canvasOf(picture), file, changedName(file.name, '.png', number));
    },
    end: () => {
      isOver = true;
      clearTimeout(waits);
      zoom.end();
      watch.disconnect();
      pages.forEach(({ stop }) => stop && stop.abort());
    },
  };
}

// Sound and video play in parts, so a long one starts at once.
function playContent({ kind }, file, lost) {
  const player = h(kind === 'video' ? 'video' : 'audio', { src: apiPath(`media/${placeOf(file)}`, file.room), controls: true, preload: 'metadata', playsinline: true, 'aria-label': oneLine(file.name, 80) });
  let isOver = false;
  // The page can take the sheet away without a word.
  player.addEventListener('timeupdate', () => { if (!player.isConnected) player.pause(); });
  player.addEventListener('error', async () => {
    if (isOver) return;
    // The player does not say why. Asking for the first byte tells it.
    const why = await ask(player.src).then((response) => { response.body?.cancel(); return UNPLAYED; }, asFailure);
    if (!isOver) lost(why);
  });
  return {
    element: stageOf('of-sound', kind === 'video' ? 'Video' : 'Sound', player),
    end: () => {
      isOver = true;
      player.pause();
      player.removeAttribute('src');
      player.load();
    },
  };
}
