// The building blocks every view is made of, as in the window.

// Icons are 14 pixels in badges and small lines, 16 in controls and texts, 18 in
// lists and 20 at the title of a card.
const icons = new Map();
function icon(name, pixels = 16, tone = 'plain', tip = null) {
  const key = `${name} ${pixels} ${tone} ${tip}`;
  // A copy is made much faster than a new one.
  if (!icons.has(key)) {
    icons.set(key, svg('svg', {
      class: `icon ${tone}`, viewBox: '0 0 256 256', width: pixels, height: pixels, 'aria-hidden': 'true', 'data-tip': tip,
    }, svg('path', { d: ICONS[name] })));
  }
  const copy = icons.get(key).cloneNode(true);
  // Where the same one is, nothing has to be compared.
  copy.sign = key;
  return copy;
}

// Texts on one line, cut where the space ends.
const word = (text, kind = '', tip = null) => h('span', { class: `cut ${kind}`, 'data-tip': tip }, text);
const faint = (text, tip = null) => word(text, 'faint', tip);
// An explanation that may take several lines.
// A command is between two marks. A mark without a partner is a sign like any other.
const withCode = (text) => {
  const parts = typeof text === 'string' ? text.split('\x60') : [];
  return parts.length % 2 ? parts.map((part, place) => (place % 2 ? h('code', null, part) : part)) : text;
};
const note = (text) => h('p', { class: 'note' }, withCode(text));
const heading = (text, tip = null) => h('h2', { class: 'cut heading', 'data-tip': tip }, text);

const line = (...kids) => h('div', { class: 'line' }, ...kids);
// Fills the line, so that what follows is at the right end.
const grow = (...kids) => h('div', { class: 'line grow' }, ...kids);
// What belongs together, without a frame: space keeps it apart from the rest.
const block = (props, ...kids) => h('section', { ...props, class: `block ${(props && props.class) || ''}` }, ...kids);
// A group with a heading, and at its right a word that does something.
const section = (key, title, action, ...kids) => h('section', { key, class: 'section' },
  h('div', { class: 'line part' }, grow(heading(title)), action), ...kids);

// A name, what it means, and at the right what changes it.
const setting = (name, about, control) => h('div', { key: `set ${name}`, class: 'line wraps' }, h('div', { class: 'lines grow' }, word(name, 'medium'), h('span', { class: 'small soft' }, about)), control);

// An icon and a word, so that a state never depends on its colour.
const badge = (glyph, text, tone, tip = null) =>
  h('span', { class: `badge ${tone}`, 'data-tip': tip }, icon(glyph, 16, tone), h('span', { class: 'cut' }, text));

// Two who are there and one who works, with what is missing in the middle.
const drawnFor = (glyph) => svg('svg', { class: 'art', viewBox: '0 0 180 112', 'aria-hidden': 'true' },
  svg('path', { class: 'way', d: 'M46 72Q90 8 134 60' }), svg('circle', { cx: 36, cy: 82, r: 22 }), svg('circle', { cx: 144, cy: 74, r: 22 }),
  svg('circle', { class: 'lit', cx: 90, cy: 32, r: 14 }), svg('path', { class: 'glyph', transform: 'translate(132 62) scale(.094)', d: ICONS[glyph] }));

// What an empty list says: what belongs here and how to get it.
const empty = (glyph, title, help, ...more) => h('div', { key: `empty ${title}`, class: 'empty' },
  drawnFor(glyph), h('h2', { class: 'heading' }, title), note(help), ...more);

// Seen only if it takes longer than a moment, so that nothing flashes.
const waitFor = (what) => h('div', { key: `awaited ${what}`, class: 'fills awaited' }, empty('HOURGLASS', what, 'This usually takes a moment.'));

// Keeps the room of what comes later, so that nothing below it moves then. What is given
// here has invented values: nobody sees, reads or reaches it. `said` stands in its place.
const ghost = (key, said, ...kids) => h('div', { key: `ghost ${key}`, class: 'ghost' }, h('p', { class: 'ghost-said faint' }, said), h('div', { class: 'ghost-body', 'aria-hidden': 'true', inert: true }, kids));

// A scrolling column that fills the rest of the view. `WIDEST` keeps its lines
// readable.
const WIDEST = 860;
const column = (name, widest, ...kids) => h('div', { key: name, id: `scroll-${name}`, class: 'scroll edge' },
  h('div', { class: 'column', css: { 'max-width': widest ? `${widest}px` : 'none' } }, ...kids));

// One or more keys, as they are named on them.
const keys = (...names) => h('span', { class: 'keys' }, names.map((name) => h('kbd', null, name)));

// How far something is, with the amount as text beside it by the caller.
const progress = (share, name) => {
  const percent = Math.round(Math.min(Math.max(share, 0), 1) * 100);
  return h('div', {
    class: 'progress', role: 'progressbar', 'aria-label': name,
    'aria-valuemin': 0, 'aria-valuemax': 100, 'aria-valuenow': percent,
  }, h('div', { css: { width: `${percent}%` } }));
};

// The title line of a view, with its actions at the right. Where the navigation is
// at the bottom, it also has the search and whose room it is.
const header = (title, about, ...actions) => h('header', { class: 'line head' },
  h('div', { class: 'lines grow' }, h('h1', { class: 'cut title' }, title),
    isNarrow() && whoseLine(), about && h('p', { class: 'small soft cut' }, about)),
  ...actions, isNarrow() && searchButton());

// What, why and how to fix it.
const failureLines = (failure) => [
  h('p', { class: 'problem' }, `${failure.message}${failure.code ? ` [${failure.code}]` : ''}`),
  note(`Why: ${failure.why}`),
  note(`Fix: ${failure.fix}`),
  failure.code && state.status && latePart(ways, 'explainPart', failure.code),
];

// One line: its name, how it is, and what changes it or leads to it.
const stateLine = (name, now, ...controls) => h('div', { key: `state ${name}`, class: 'line state-line' }, h('div', { class: 'line grow named' }, word(name, 'medium'), now), controls);
