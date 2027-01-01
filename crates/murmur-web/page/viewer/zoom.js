// Makes what is in a stage larger and smaller: with the buttons, the keys + and -, the
// wheel with Ctrl, two fingers and a double press. The stage scrolls by itself.

const LARGEST = 8;
const STEP = 1.25;

// `parts` are { width, height, box } in pixels at the scale 1. `fits` gets the room of the
// stage and returns the scale at which all can be seen well. `told` hears of each change.
function zoomOf(stage, inside, parts, fits, told) {
  let scale = null;
  const fit = () => Math.max(fits(Math.max(stage.clientWidth, 1), Math.max(stage.clientHeight, 1)), 0.01);
  const now = () => scale ?? fit();
  const place = () => {
    const by = now();
    for (const { width, height, box } of parts) {
      box.style.setProperty('width', `${Math.max(width * by, 1)}px`);
      box.style.setProperty('height', `${Math.max(height * by, 1)}px`);
    }
    told();
  };
  // What is at this place of the screen stays there.
  const set = (next, x = null, y = null) => {
    const room = stage.getBoundingClientRect();
    const [left, top] = [x ?? room.left + room.width / 2, y ?? room.top + room.height / 2];
    const old = inside.getBoundingClientRect();
    const [across, down] = [(left - old.left) / Math.max(old.width, 1), (top - old.top) / Math.max(old.height, 1)];
    scale = next === null ? null : Math.min(Math.max(next, Math.min(fit() / 2, 0.25)), LARGEST);
    place();
    const made = inside.getBoundingClientRect();
    stage.scrollBy(made.left + across * made.width - left, made.top + down * made.height - top);
  };
  const isFit = () => scale === null || Math.abs(scale / fit() - 1) < 0.01;

  stage.addEventListener('wheel', (event) => {
    if (!event.ctrlKey && !event.metaKey) return;
    event.preventDefault();
    set(now() * Math.exp(-Math.max(-60, Math.min(60, event.deltaY)) / 200), event.clientX, event.clientY);
  }, { passive: false });
  stage.addEventListener('dblclick', (event) => set(isFit() ? Math.max(fit() * 2.5, 1) : null, event.clientX, event.clientY));

  let pinch = null;
  const two = ({ touches: [one, other] }) => ({
    apart: Math.max(Math.hypot(one.clientX - other.clientX, one.clientY - other.clientY), 1),
    x: (one.clientX + other.clientX) / 2, y: (one.clientY + other.clientY) / 2,
  });
  stage.addEventListener('touchstart', (event) => { pinch = event.touches.length === 2 ? { ...two(event), from: now() } : null; }, { passive: true });
  stage.addEventListener('touchmove', (event) => {
    if (!pinch || event.touches.length !== 2) return;
    event.preventDefault();
    const { apart, x, y } = two(event);
    stage.scrollBy(pinch.x - x, pinch.y - y);
    set((pinch.from * apart) / pinch.apart, x, y);
    Object.assign(pinch, { x, y });
  }, { passive: false });
  stage.addEventListener('touchend', () => { pinch = null; });

  const watch = new ResizeObserver(() => place());
  watch.observe(stage);
  return {
    now, place,
    words: () => `${Math.round(now() * 100)}%`,
    larger: () => set(now() * STEP),
    smaller: () => set(now() / STEP),
    fit: () => set(null),
    end: () => watch.disconnect(),
  };
}

// A mouse takes hold of a picture and moves it. Fingers do that by themselves.
function holdToMove(stage) {
  let held = null;
  stage.addEventListener('pointerdown', (event) => {
    if (event.pointerType !== 'mouse' || event.button !== 0 || event.target === stage) return;
    held = { x: event.clientX, y: event.clientY };
    stage.setPointerCapture(event.pointerId);
  });
  stage.addEventListener('pointermove', (event) => {
    if (!held) return;
    stage.scrollBy(held.x - event.clientX, held.y - event.clientY);
    held = { x: event.clientX, y: event.clientY };
  });
  for (const end of ['pointerup', 'pointercancel']) stage.addEventListener(end, () => { held = null; });
}

// Each has a key of its own, so that the next file never stays hidden behind this one.
let stages = 0;
function stageKey() {
  stages += 1;
  return `stage ${stages}`;
}
const stageOf = (kind, name, ...kids) => h('div', { key: stageKey(), class: `viewer-stage ${kind}`, tabindex: 0, role: 'region', 'aria-label': name, 'data-kept': true }, ...kids);
