// Reads the few signs of Markdown that agents write. It knows no HTML, and what it does
// not know stays as it was written. The window reads the same in `format.rs`, and
// `tests/formats.json` holds what both make of it.
//
// A block is { is, spans } with `is` one of text, head, item, quote, or a code with a
// text, a table with rows of cells, or a rule. A span is { text } with b, i, s, c or to.

// How far the end of a bold or slanted part may be, and how deep one is in another.
const REACH = 1000;
const DEEPEST = 4;

const isBlank = (letter) => letter === undefined || /\s/.test(letter);
const isWordy = (letter) => letter !== undefined && /[\p{L}\p{N}]/u.test(letter);
const isMark = (line) => /^\s{0,3}(?:-{3,}|\*{3,}|_{3,})\s*$/.test(line);
const isDelimiter = (line) => line !== undefined && line.includes('|') && /^\s*\|?(?:\s*:?-+:?\s*\|)*\s*:?-+:?\s*\|?\s*$/.test(line);

function readText(text) {
  const lines = text.split('\n');
  const blocks = [];
  let open = null;
  // Lines of one paragraph, item or quote belong together.
  const add = (is, line, more) => {
    open = { is, line, ...more };
    blocks.push(open);
  };
  for (let at = 0; at < lines.length; at += 1) {
    const line = lines[at];
    const fence = /^\s*(`{3,}|~{3,})\s*([^`]*)$/.exec(line);
    if (fence) {
      const inside = [];
      const isEnd = (one) => one.trim().startsWith(fence[1]) && !one.trim().replaceAll(fence[1][0], '');
      for (at += 1; at < lines.length && !isEnd(lines[at]); at += 1) inside.push(lines[at]);
      blocks.push({ is: 'code', lang: fence[2].trim().split(/\s/)[0], text: inside.join('\n') });
      open = null;
      continue;
    }
    if (line.includes('|') && isDelimiter(lines[at + 1])) {
      const rows = [cellsOf(line)];
      for (at += 2; at < lines.length && lines[at].includes('|'); at += 1) rows.push(cellsOf(lines[at]));
      at -= 1;
      const width = rows[0].length;
      blocks.push({ is: 'table', rows: rows.map((row) => Array.from({ length: width }, (_, place) => spansOf(row[place] || ''))) });
      open = null;
      continue;
    }
    const head = /^\s{0,3}(#{1,6})\s+(.+?)\s*#*$/.exec(line);
    const item = /^(\s*)([-*+•]|\d{1,4}[.)])\s+(?:\[([ xX])\]\s+)?(.*)$/.exec(line);
    const quoted = /^\s{0,3}>\s?(.*)$/.exec(line);
    if (!line.trim()) open = null;
    else if (isMark(line)) {
      blocks.push({ is: 'rule' });
      open = null;
    } else if (head) {
      add('head', head[2], { level: head[1].length });
      open = null;
    } else if (item) {
      const mark = /\d/.test(item[2]) ? item[2] : '•';
      const depth = Math.min(Math.floor(item[1].replaceAll('\t', '    ').length / 2), 4);
      add('item', item[4], { depth, mark: item[3] ? (item[3] === ' ' ? '☐' : '☑') : mark });
    } else if (quoted) {
      if (open && open.is === 'quote') open.line += `\n${quoted[1]}`;
      else add('quote', quoted[1]);
    } else if (open && open.is !== 'quote') open.line += `\n${open.is === 'item' ? line.trim() : line}`;
    else add('text', line);
  }
  return blocks.map(({ line, ...block }) => (line === undefined ? block : { ...block, spans: spansOf(line) }));
}

// The words alone, without any marks, for a preview.
const plainText = (text) => readText(text).map(({ spans, rows, text: code }) => (code ?? [spans || [], ...(rows || []).flat()].map((some) => some.map((span) => span.text).join('')).join(' '))).join('\n');

const cellsOf = (line) => line.trim().replace(/^\|/, '').replace(/\|$/, '').split('|').map((cell) => cell.trim());

function spansOf(text, look = {}, deep = 0) {
  const spans = [];
  let plain = '';
  const flush = () => {
    if (plain) spans.push({ ...look, text: plain });
    plain = '';
  };
  let at = 0;
  while (at < text.length) {
    const letter = text[at];
    const found = letter === '\\' && /[\\*_`~[\]]/.test(text[at + 1] || '') ? { end: at + 2, plain: text[at + 1] }
      : letter === '`' ? codeAt(text, at)
        : letter === '[' ? namedLinkAt(text, at)
          : letter === 'h' && !isWordy(text[at - 1]) ? linkAt(text, at)
            : /[*_~]/.test(letter) && deep < DEEPEST ? styledAt(text, at) : null;
    if (!found) {
      plain += letter;
      at += 1;
      continue;
    }
    if (found.plain) plain += found.plain;
    else {
      flush();
      if (found.span) spans.push({ ...look, ...found.span });
      else spans.push(...spansOf(found.inside, { ...look, [found.look]: true }, deep + 1));
    }
    at = found.end;
  }
  flush();
  return spans;
}

function codeAt(text, at) {
  let count = 1;
  while (text[at + count] === '`') count += 1;
  const mark = '`'.repeat(count);
  const last = Math.min(text.length, at + REACH);
  let end = at + count;
  while (end < last && !(text.startsWith(mark, end) && text[end - 1] !== '`' && text[end + count] !== '`')) end += 1;
  if (end >= last) return { end: at + count, plain: mark };
  const inside = text.slice(at + count, end);
  return { end: end + count, span: { c: true, text: /^ .*[^ ].* $/s.test(inside) ? inside.slice(1, -1) : inside } };
}

// Nothing but the web, and only names that cannot look like another one.
const isAddress = (to) => /^https?:\/\/[a-z0-9.-]+(?::\d+)?(?:[/?#][^\s<>"]*)?$/i.test(to);

function namedLinkAt(text, at) {
  const [whole, name, to] = /^\[([^\][\n]{1,300})\]\((https?:\/\/[^\s<>"]{1,2000}?)\)(?!\))/.exec(text.slice(at, at + 2400)) || [];
  return whole && isAddress(to) ? { end: at + whole.length, span: { text: name, to } } : null;
}

function linkAt(text, at) {
  let [to] = /^https?:\/\/[^\s<>"`]+/.exec(text.slice(at, at + 2000)) || [''];
  // The sentence goes on after it.
  while (/[.,;:!?'*_\])]$/.test(to) && !(to.endsWith(')') && to.split('(').length >= to.split(')').length)) to = to.slice(0, -1);
  return isAddress(to) ? { end: at + to.length, span: { text: to, to } } : null;
}

const STYLES = [['**', 'b'], ['__', 'b'], ['~~', 's'], ['*', 'i'], ['_', 'i']];

function styledAt(text, at) {
  const [mark, look] = STYLES.find(([one]) => text.startsWith(one, at)) || [];
  if (!mark) return null;
  const size = mark.length;
  const isWord = mark[0] === '_';
  if (isBlank(text[at + size]) || (isWord && isWordy(text[at - 1]))) return { end: at + size, plain: mark };
  const last = Math.min(text.length, at + REACH);
  for (let end = at + size + 1; end < last; end += 1) {
    if (!text.startsWith(mark, end) || isBlank(text[end - 1])) continue;
    if (size === 1 && (text[end + 1] === mark || text[end - 1] === mark)) continue;
    // Of three signs the last two close it.
    if (size === 2 && text.startsWith(mark, end + 1)) continue;
    if (isWord && isWordy(text[end + size])) continue;
    return { end: end + size, look, inside: text.slice(at + size, end) };
  }
  return { end: at + size, plain: mark };
}
