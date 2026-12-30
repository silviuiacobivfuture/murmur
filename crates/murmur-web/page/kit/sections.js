// One long page instead of tabs, with a button for each part that leads there.

// The part each page was sent to, and where that was. A short part near the end
// cannot reach the top, so its place alone would not tell which one was meant.
const jumps = new Map();

// Which part is read now: the last one that began above this.
function partAt(name, ids) {
  const live = document.getElementById(`scroll-${name}`);
  const jump = jumps.get(name);
  if (!live) return jump ? jump.id : ids[0];
  const { scrollTop: top, clientHeight, scrollHeight } = live;
  if (jump && ids.includes(jump.id) && (jump.top === null || Math.abs(jump.top - top) < 2)) return jump.id;
  if (top > 0 && top + clientHeight >= scrollHeight - 2) return ids.at(-1);
  const edge = live.getBoundingClientRect().top + 24;
  const begun = ids.filter((id) => {
    const part = document.getElementById(`part-${id}`);
    return part && part.getBoundingClientRect().top <= edge;
  });
  return begun.at(-1) || ids[0];
}

function jumpTo(name, id) {
  jumps.set(name, { id, top: null });
  const title = document.getElementById(`title-${id}`);
  document.getElementById(`part-${id}`).scrollIntoView({ block: 'start' });
  jumps.set(name, { id, top: document.getElementById(`scroll-${name}`).scrollTop });
  // The keyboard and a screen reader go on from there.
  title.focus({ preventScroll: true });
  draw();
  showJump(id);
}

// Goes to a part of a page that is not drawn yet, once it is.
let nextJump = null;
function jumpLater(name, id) {
  nextJump = { name, id, view: state.view };
  draw();
}
function giveJump() {
  if (!nextJump) return;
  const { name, id, view } = nextJump;
  const isThere = document.getElementById(`part-${id}`);
  if (isThere || state.view !== view) nextJump = null;
  if (isThere) jumpTo(name, id);
}

// On a phone the buttons are wider than the screen.
function showJump(id) {
  document.getElementById(`jump-${id}`).scrollIntoView({ block: 'nearest', inline: 'center' });
}

// Each part is an id, an icon, a title and what makes its contents. The name of
// the page is said to screen readers.
function sections(name, title, parts) {
  const shown = parts.filter(Boolean);
  const ids = shown.map(([id]) => id);
  const now = partAt(name, ids);
  return h('div', { key: name, class: 'sections' },
    h('nav', { class: 'jumps', 'aria-label': `Parts of ${title}` }, shown.map(([id, glyph, label]) =>
      h('button', {
        type: 'button', id: `jump-${id}`, class: `row jump ${id === now ? 'selected' : ''}`,
        'aria-current': id === now ? 'true' : null, onclick: () => jumpTo(name, id),
      }, icon(glyph), word(label)))),
    h('div', { id: `scroll-${name}`, class: 'scroll edge', onscroll: () => {
      const next = partAt(name, ids);
      if (next === now) return;
      draw();
      showJump(next);
    } },
      h('div', { class: 'column' }, shown.map(([id, , label, make]) =>
        h('section', { key: id, id: `part-${id}`, class: 'part', 'aria-labelledby': `title-${id}` },
          h('h2', { id: `title-${id}`, class: 'heading', tabindex: '-1' }, label), make())))));
}
