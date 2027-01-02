// Buttons, fields and rows. Each explains itself: by a word, a tooltip, and the
// reason when it cannot be used.

// Options: icon, look (primary for the one that is meant, danger or bare), small, tip, blocked (why it
// cannot be used now), bareIcon (no visible word), id, key and more attributes.
function button(label, onclick, options = {}) {
  const { icon: glyph, look: kind = '', small, tip, blocked: reason, bareIcon, ...more } = options;
  const about = reason || (bareIcon ? tip || label : tip);
  return h('button', {
    type: 'button',
    class: `button ${kind} ${small ? 'small' : ''} ${bareIcon ? 'only' : ''}`,
    'aria-label': bareIcon ? label : null,
    // It stays reachable, so that the reason can be read.
    'aria-disabled': reason ? 'true' : null,
    'aria-description': about && about !== label ? about : null,
    'data-tip': about || null,
    'data-why': reason ? '' : null,
    onclick: reason ? null : onclick,
    ...more,
  }, glyph && icon(glyph, bareIcon ? 20 : 18, 'own'), !bareIcon && h('span', { class: 'cut' }, label));
}

const iconButton = (glyph, name, onclick, options) =>
  button(name, onclick, { icon: glyph, look: 'bare', bareIcon: true, ...options });

// A clickable line in a list, as wide as the list. Options: key, height,
// selected, bleed, leads (it opens something, which a caret at its end shows),
// name (for screen readers), tip, drop, css and paint (of `lookOf`). Heights grow with the text.
function row(options, onclick, ...kids) {
  const { height, selected, bleed, leads, name, tip, drop, css, paint = '', ...more } = options;
  return h('button', {
    type: 'button',
    class: `row ${paint} ${selected ? 'selected' : ''} ${bleed ? 'bleed' : ''} ${drop && state.drag.target === drop ? 'target' : ''}`,
    'aria-label': name,
    'aria-current': selected ? 'true' : null,
    'data-tip': tip,
    'data-drop': drop,
    css: { height: height ? rem(height) : null, ...css },
    onclick,
    ...more,
  }, ...kids, leads && icon('CARET_RIGHT', 16, 'leads'));
}

// A one-line text field. The hint also names it for screen readers.
function field(id, hint, value, oninput, options = {}) {
  const { icon: glyph, ...more } = options;
  return h('label', { key: id, class: 'well field' }, glyph && icon(glyph),
    h('input', {
      id, type: 'text', placeholder: hint, 'aria-label': hint, value,
      autocomplete: 'off', autocapitalize: 'none', spellcheck: 'false', enterkeyhint: 'done',
      oninput: (event) => {
        oninput(event.target.value);
        draw();
      },
      ...more,
    }));
}

// One choice out of a few, all visible: a list of value, icon and name. The words
// are enough here, and the line under one shows the choice. `why` is why none can be
// chosen now.
function segmented(name, options, current, choose, why = null) {
  const move = (event) => {
    const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (!by) return;
    event.preventDefault();
    if (why) return;
    const place = options.findIndex(([value]) => value === current);
    const [next] = options[(place + by + options.length) % options.length];
    choose(next);
    wantFocus(`${name}-${next}`);
  };
  return h('div', { class: 'segments', role: 'radiogroup', 'aria-label': name, onkeydown: move },
    options.map(([value, , label]) => h('button', {
      type: 'button', id: `${name}-${value}`, class: `segment ${value === current ? 'selected' : ''}`,
      role: 'radio', 'aria-checked': String(value === current), tabindex: value === current ? 0 : -1,
      'aria-disabled': why ? 'true' : null, 'data-tip': why, 'data-why': why ? '' : null, onclick: why ? null : () => choose(value),
    }, label)));
}

// How large the Human made the text, which rows of a fixed height have to follow.
const rem = (pixels) => `${pixels / 16}rem`;
const textScale = () => (parseFloat((window.getComputedStyle ? getComputedStyle(document.documentElement) : {}).fontSize) || 16) / 16;

// Where the rows of a long list begin, and at last where it ends. `pixels` is the
// height of each, or tells the one of an entry.
function topsOf(pixels, items, scale = 1) {
  let top = 0;
  const tops = items.map((entry) => {
    const begins = top;
    top += (typeof pixels === 'function' ? pixels(entry) : pixels) * scale;
    return begins;
  });
  return [...tops, top];
}

// A list of rows that can be very long: only the visible ones exist. `item` gets an
// entry and the place for its row.
function longList(id, pixels, items, item) {
  const tops = topsOf(pixels, items, textScale());
  const live = document.getElementById(id);
  const from = live ? live.scrollTop : 0;
  const to = from + (live ? live.clientHeight : innerHeight);
  const first = Math.max(0, tops.findLastIndex((top) => top <= from) - 6);
  const last = Math.min(items.length, tops.filter((top) => top < to).length + 6);
  return h('div', { key: id, id, class: 'scroll long', onscroll: () => { if (isPassed(id, first, last, tops)) draw(); } },
    h('div', { class: 'tall', css: { height: `${tops.at(-1)}px` } },
      items.slice(first, last).map((entry, index) => item(entry, { top: `${tops[first + index]}px` }))));
}

// Whether a long list was scrolled so far that other rows are needed.
function isPassed(id, first, last, tops) {
  const { scrollTop: top, clientHeight } = document.getElementById(id);
  return (first > 0 && top < tops[first + 2]) || (last < tops.length - 1 && top + clientHeight > tops[last - 2]);
}

// Scrolls a long list so that an entry can be seen. It exists only after that.
function reveal(id, from, height) {
  const live = document.getElementById(id);
  if (!live) return;
  const [top, end] = [from * textScale(), (from + height) * textScale()];
  if (top < live.scrollTop) live.scrollTop = top;
  else if (end > live.scrollTop + live.clientHeight) live.scrollTop = end - live.clientHeight;
}

let focusNext = null;
// Gives the focus to an element once it has been drawn.
function wantFocus(id) {
  focusNext = id;
  draw();
}

function giveFocus() {
  if (!focusNext) return;
  const element = document.getElementById(focusNext);
  focusNext = null;
  // Where the keyboard is must be seen, also after a click opened a dialog.
  if (element) element.focus({ focusVisible: true });
}

// One of several ways that are seen at once, with what it means. `about` says why not if
// it cannot be chosen.
const choiceRow = ({ key, isOn, can = true, glyph, title, about, ...more }, choose) => row({ key, height: null, bleed: true, role: 'radio', 'aria-checked': String(isOn), 'aria-disabled': can ? null : 'true', class: `row bleed folder ${isOn ? 'is-on' : ''}`, ...more },
  can ? choose : null, icon(isOn ? 'CHECK_CIRCLE' : glyph, 20, isOn ? 'accent' : 'plain'),
  h('span', { class: 'lines grow' }, word(title, 'medium'), h('span', { class: 'small soft' }, about)));
