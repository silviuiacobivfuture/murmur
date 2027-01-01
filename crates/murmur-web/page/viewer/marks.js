// Changes a picture or a page of a PDF: with a finger, a pen, a mouse, or the keys, which
// move a cross.

// Phones refuse larger canvases.
const MOST_PIXELS = 16e6;
const LONGEST_SEEN = 2048;
const KEY_STEP = 12;

function smallEnough(base) {
  const by = Math.min(Math.sqrt(MOST_PIXELS / (base.width * base.height)), 1);
  if (by === 1) return base;
  const small = h('canvas');
  Object.assign(small, { width: Math.floor(base.width * by), height: Math.floor(base.height * by) });
  small.getContext('2d').drawImage(base, 0, 0, small.width, small.height);
  return small;
}

function drawEditor(given, file, name) {
  const base = smallEnough(given);
  const steps = stepsOf({ turn: 0, crop: null, marks: [] });
  // Lines are as wide on a small picture as on a large one.
  const wide = Math.max(Math.max(base.width, base.height) / 260, 2);
  const tools = { tool: 'pen', colour: COLOURS[0][1], text: '' };
  let live = null;
  let cross = null;
  let finger = null;
  let way = null;
  const canvas = h('canvas', { class: 'viewer-paper' });
  const mark = h('div', { class: 'viewer-cross', 'aria-hidden': 'true', hidden: true });
  const inside = h('div', { class: 'viewer-sheet' }, canvas, mark);
  const element = h('div', {
    key: stageKey(), class: 'viewer-stage of-drawing', tabindex: 0, role: 'application', 'data-kept': true,
    'aria-label': 'The picture. The arrow keys move the cross. Enter begins and ends a mark',
  }, inside);
  const part = { width: 1, height: 1, box: canvas };
  const zoom = zoomOf(element, inside, [part], (across, down) => Math.min((across - 24) / part.width, (down - 24) / part.height, 1), draw);

  const paint = () => {
    way = drawAll(canvas, base, steps.now(), live, LONGEST_SEEN);
    const [width, height] = sizeOf(areaOf(base, steps.now()), steps.now().turn);
    if (part.width === width && part.height === height) return;
    Object.assign(part, { width, height });
    zoom.place();
  };
  const set = (more) => {
    steps.set({ ...steps.now(), ...more });
    paint();
    draw();
  };
  // A place on the screen as one of the picture.
  const placeAt = (x, y) => {
    const room = canvas.getBoundingClientRect();
    return backFrom(way, ((x - room.left) * canvas.width) / Math.max(room.width, 1), ((y - room.top) * canvas.height) / Math.max(room.height, 1));
  };
  const begin = (place) => {
    const { tool, colour, text } = tools;
    if (tool === 'text') {
      if (!text.trim()) {
        wantFocus('mark-text');
        return;
      }
      set({ marks: [...steps.now().marks, { tool, colour, size: wide, points: [place], text: clean(text), turn: steps.now().turn }] });
      return;
    }
    live = { tool, colour, size: wide, points: [place, place] };
    paint();
  };
  const move = (place) => {
    if (!live) return;
    if (live.tool === 'pen') live.points.push(place);
    else live.points[1] = place;
    paint();
  };
  const finish = () => {
    if (!live) return;
    const { tool, points } = live;
    const done = live;
    live = null;
    const [[x, y]] = points;
    const isLong = tool === 'pen' || points.some(([left, top]) => Math.hypot(left - x, top - y) > wide * 2);
    const crop = tool === 'crop' && cropOf(points, areaOf(base, steps.now()));
    if (crop) set({ crop });
    else if (tool !== 'crop' && isLong) set({ marks: [...steps.now().marks, done] });
    else paint();
  };
  const drop = () => {
    live = null;
    finger = null;
    paint();
  };

  canvas.addEventListener('pointerdown', (event) => {
    if (event.button !== 0) return;
    // A second finger makes the picture larger, and the first one drew nothing.
    if (finger !== null) {
      drop();
      return;
    }
    cross = null;
    mark.hidden = true;
    finger = event.pointerId;
    canvas.setPointerCapture(event.pointerId);
    begin(placeAt(event.clientX, event.clientY));
  });
  canvas.addEventListener('pointermove', (event) => {
    if (event.pointerId === finger) move(placeAt(event.clientX, event.clientY));
  });
  canvas.addEventListener('pointerup', (event) => {
    if (event.pointerId !== finger) return;
    finger = null;
    finish();
  });
  canvas.addEventListener('pointercancel', drop);

  // The cross is at a place of the screen, from the left top of the picture.
  const showCross = () => {
    const room = canvas.getBoundingClientRect();
    const outer = inside.getBoundingClientRect();
    cross ||= { x: room.width / 2, y: room.height / 2 };
    cross = { x: Math.min(Math.max(cross.x, 0), room.width), y: Math.min(Math.max(cross.y, 0), room.height) };
    mark.hidden = false;
    mark.style.setProperty('left', `${room.left - outer.left + cross.x}px`);
    mark.style.setProperty('top', `${room.top - outer.top + cross.y}px`);
    mark.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    const now = canvas.getBoundingClientRect();
    return placeAt(now.left + cross.x, now.top + cross.y);
  };
  const choose = (tool) => {
    if (live) drop();
    tools.tool = tool;
    draw();
  };
  const step = (by) => {
    if (live) drop();
    else if (by()) paint();
    draw();
  };
  paint();
  return {
    element, zoom,
    isChanged: steps.isChanged,
    canUndo: () => steps.canUndo() || Boolean(live),
    undo: () => step(steps.undo),
    redo: () => step(steps.redo),
    key(event) {
      if (document.activeElement !== element || event.ctrlKey || event.metaKey || event.altKey) return false;
      const by = { ArrowDown: [0, 1], ArrowUp: [0, -1], ArrowRight: [1, 0], ArrowLeft: [-1, 0] }[event.key];
      if (by) {
        const far = event.shiftKey ? 1 : KEY_STEP;
        if (cross) Object.assign(cross, { x: cross.x + by[0] * far, y: cross.y + by[1] * far });
        move(showCross());
        return true;
      }
      if (event.key === 'Escape' && live) {
        drop();
        return true;
      }
      if (event.key !== 'Enter' && event.key !== ' ') return false;
      if (live) finish();
      else begin(showCross());
      return true;
    },
    bar: () => [
      h('div', { key: 'tools', class: 'viewer-tools' },
        segmented('Tool', TOOLS, tools.tool, choose),
        button('Turn', () => set({ turn: (steps.now().turn + 1) % 4 }), { icon: 'ARROWS_CLOCKWISE', small: true, tip: 'Turn it to the right' })),
      tools.tool === 'text' && field('mark-text', 'Your text, then press on the picture', tools.text, (text) => { tools.text = text; }, { maxlength: 200 }),
      tools.tool !== 'crop' ? h('div', { key: 'colours', class: 'viewer-colours', role: 'radiogroup', 'aria-label': 'Colour' }, COLOURS.map(([word, colour]) => h('button', {
        key: word, type: 'button', role: 'radio', 'aria-checked': String(colour === tools.colour), 'aria-label': word, 'data-tip': word, class: 'viewer-colour', css: { '--colour': colour },
        onclick: () => {
          tools.colour = colour;
          draw();
        },
      }))) : note('Draw a frame around the part that stays.'),
    ],
    make: () => new Promise((resolve, reject) => {
      const whole = h('canvas');
      drawAll(whole, base, steps.now());
      const type = /\.jpe?g$/i.test(name) ? 'image/jpeg' : 'image/png';
      whole.toBlob((blob) => (blob ? resolve(new File([blob], name, { type })) : reject(UNREADABLE)), type, 0.92);
    }),
    end: () => zoom.end(),
  };
}
