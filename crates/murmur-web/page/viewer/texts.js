// Texts: Markdown with its formats, code with colours and the numbers of its lines, and
// all others as they are.

const LINES_AT_ONCE = 200;
const BLOCKS_AT_ONCE = 120;
const MOST_HITS = 10000;

// Where the words are in a text. Some letters change their length, and then it has to be
// written in the same way.
function hitsIn(text, words) {
  const lower = text.toLowerCase();
  const isSame = lower.length === text.length;
  const [inside, wanted] = isSame ? [lower, words.toLowerCase()] : [text, words];
  const hits = [];
  for (let at = inside.indexOf(wanted); wanted && at >= 0 && hits.length < MOST_HITS; at = inside.indexOf(wanted, at + wanted.length)) hits.push([at, at + wanted.length]);
  return hits;
}

// Marks one of the places that were found, and goes there.
function goToMark(element, marks) {
  for (const old of element.querySelectorAll('mark.found-here')) old.classList.remove('found-here');
  for (const mark of marks) mark.classList.add('found-here');
  if (marks[0]) marks[0].scrollIntoView({ block: 'center', inline: 'nearest' });
}

// Long texts are on the page as parts of a few lines. Only those that are near get their
// colours, since these take the most time.
function plainContent(source, language = null) {
  const text = clean(source);
  const lines = text.split('\n');
  if (lines.length > 1 && !lines.at(-1)) lines.pop();
  const parts = [];
  for (let line = 0, at = 0; line < lines.length; line += LINES_AT_ONCE) {
    const some = lines.slice(line, line + LINES_AT_ONCE);
    const until = at + some.join('\n').length;
    parts.push({ at, until, isNear: false, isPainted: false, words: h('pre', null, text.slice(at, until)), numbers: language && h('pre', { class: 'viewer-numbers', 'aria-hidden': 'true' }, some.map((_, index) => line + index + 1).join('\n')) });
    at = until + 1;
  }
  const boxes = parts.map(({ words, numbers }) => h('div', { class: 'viewer-part' }, numbers, words));
  const element = stageOf(language ? 'of-code' : 'of-text', 'Text', h('div', { class: 'viewer-lines' }, boxes));
  let colours = null;
  let hits = [];

  const paint = (part) => {
    if (part.isPainted) return;
    part.isPainted = true;
    colours ||= language ? coloursOf(text, language) : [];
    part.words.replaceChildren(...piecesOf(text, part.at, part.until, colours, hits).map(({ text: piece, kind, hit }) => {
      const inside = kind ? h('span', { class: `code-${kind}` }, piece) : document.createTextNode(piece);
      return hit === null ? inside : h('mark', { 'data-hit': hit }, inside);
    }));
  };
  const watch = new IntersectionObserver((seen) => {
    for (const { target, isIntersecting } of seen) {
      const part = parts[boxes.indexOf(target)];
      part.isNear = isIntersecting;
      if (isIntersecting) paint(part);
    }
  }, { root: element, rootMargin: '100% 0px' });
  boxes.forEach((box) => watch.observe(box));
  return {
    element,
    find(words) {
      hits = hitsIn(text, words);
      for (const part of parts) {
        part.isPainted = false;
        if (part.isNear) paint(part);
      }
      return hits.length;
    },
    goToHit(number) {
      const [from] = hits[number];
      paint(parts.findLast(({ at }) => at <= from));
      goToMark(element, [...element.querySelectorAll(`mark[data-hit="${number}"]`)]);
    },
    end: () => watch.disconnect(),
  };
}

// As in messages. The end of a long one is made when it is near.
function formattedContent(source) {
  const { readText, paintBlock } = chat.made;
  const blocks = readText(clean(source));
  const inside = h('div', { class: 'said-text viewer-said' });
  const end = h('div', { class: 'viewer-end' });
  const element = stageOf('of-markdown', 'Text', inside, end);
  let made = 0;
  let words = '';
  const add = (count) => {
    const until = Math.min(made + count, blocks.length);
    for (; made < until; made += 1) inside.append(paintBlock(blocks[made], made, words));
  };
  const watch = new IntersectionObserver((seen) => {
    if (!seen.some(({ isIntersecting }) => isIntersecting)) return;
    add(BLOCKS_AT_ONCE);
    // It tells again only once it was away, and a short part does not push it that far.
    watch.unobserve(end);
    if (made < blocks.length) watch.observe(end);
  }, { root: element, rootMargin: '100% 0px' });
  add(BLOCKS_AT_ONCE);
  watch.observe(end);
  let marks = [];
  return {
    element,
    find(wanted) {
      words = wanted.toLowerCase();
      const count = words ? blocks.length : made;
      inside.replaceChildren();
      made = 0;
      add(count);
      marks = [...inside.querySelectorAll('mark')];
      return marks.length;
    },
    goToHit: (number) => goToMark(inside, [marks[number]]),
    end: () => watch.disconnect(),
  };
}

// Markdown can be seen as it was written too. `turn` changes between both.
function textContent(seen, file, overlay) {
  const { kind, text, language } = seen;
  const edit = seen.exact && (async () => textEditor(text, kind, file));
  const plain = (more) => ({ ...plainContent(text, kind === 'code' ? language : null), edit, ...more });
  if (kind !== 'markdown') return plain();
  const swap = (content) => {
    overlay.content.end();
    overlay.content = content();
    if (overlay.find !== null) findNowIn(overlay, overlay.find);
    draw();
  };
  const formatted = () => ({ ...formattedContent(text), edit, turn: ['Show its text', () => swap(source)] });
  const source = () => plain({ turn: ['Show its formats', () => swap(formatted)] });
  return formatted();
}
