// Shows a text with its formats. Everything goes on the page as text, so nothing in it
// can become a part of the page.

// What an address or a task looks like in a text.
const NAMED = /[a-z0-9][a-z0-9-]*@[a-z0-9][a-z0-9-]*|#?\b[A-Z][A-Z0-9]{0,11}-\d{1,7}\b/g;

function paintText(text, find = '') {
  return readText(text).map((block, index) => paintBlock(block, index, find));
}

function paintBlock(block, index, find) {
  const { is, spans, depth, mark } = block;
  const inside = spans && paintSpans(spans, find);
  if (is === 'code') return codeBlock(block, index, find);
  if (is === 'rule') return h('hr', { key: index });
  if (is === 'head') return h('h3', { key: index, class: 'text said-head' }, inside);
  if (is === 'quote') return h('blockquote', { key: index, class: 'text soft' }, inside);
  if (is === 'item') {
    return h('div', { key: index, class: 'item', role: 'listitem', css: { 'padding-left': `${depth * 18}px` } },
      h('span', { class: 'item-mark soft', 'aria-label': { '☐': 'Open:', '☑': 'Done:' }[mark] }, mark), h('p', { class: 'text' }, inside));
  }
  if (is === 'table') {
    const [head, ...rows] = block.rows;
    const cells = (tag, row) => h('tr', null, row.map((cell) => h(tag, null, paintSpans(cell, find))));
    return h('div', { key: index, class: 'sideways', tabindex: 0, role: 'region', 'aria-label': 'Table' }, h('table', null, h('thead', null, cells('th', head)), h('tbody', null, rows.map((row) => cells('td', row)))));
  }
  return h('p', { key: index, class: 'text' }, inside);
}

const codeBlock = ({ lang, text }, index, find) => h('div', { key: index, class: 'listing' },
  h('div', { class: 'line code-head' }, grow(faint(oneLine(lang, 24) || 'Code')),
    button('Copy', () => copyText(text, 'Copied the code'), { icon: 'COPY', small: true, look: 'bare', 'aria-label': 'Copy the code' })),
  h('pre', { class: 'sideways', tabindex: 0 }, findIn(text, find)));

const paintSpans = (spans, find) => spans.map((span) => {
  if (span.to) return webLink(span, find);
  let inside = span.c ? findIn(span.text, find) : named(span.text, find);
  if (span.c) inside = h('code', null, inside);
  if (span.b) inside = h('strong', null, inside);
  if (span.i) inside = h('em', null, inside);
  return span.s ? h('s', null, inside) : inside;
});

// A name can say anything, so the machine that a link leads to is beside it.
function webLink({ text, to }, find) {
  const { host } = new URL(to);
  return [h('a', { href: to, target: '_blank', rel: 'noopener noreferrer', 'data-tip': to }, findIn(text, find)), text !== to && h('span', { class: 'faint' }, ` (${host})`)];
}

// Agents and tasks that this room knows can be opened where they are named.
function named(text, find) {
  const parts = [];
  let from = 0;
  for (const { 0: name, index } of text.matchAll(NAMED)) {
    const key = name.replace('#', '');
    const open = name.includes('@') ? agentAt(name) && (() => openAgent(name)) : openTasks().some((task) => task.key === key) && (() => openTask(key));
    if (!open) continue;
    const look = name.includes('@') && lookOf(name);
    parts.push(findIn(text.slice(from, index), find), h('button', { type: 'button', class: `mention ${look ? `${look.paint} who-name` : ''}`, onclick: open }, look && whoIcon(look, 14), findIn(name, find)));
    from = index + name.length;
  }
  return [...parts, findIn(text.slice(from), find)];
}

// Marks what is looked for.
function findIn(text, find) {
  if (!find) return text;
  const lower = text.toLowerCase();
  // Some letters change their length, and then no place would fit.
  if (lower.length !== text.length) return text;
  const parts = [];
  let from = 0;
  for (let at = lower.indexOf(find); at >= 0; at = lower.indexOf(find, from)) {
    parts.push(text.slice(from, at), h('mark', null, text.slice(at, at + find.length)));
    from = at + find.length;
  }
  return [...parts, text.slice(from)];
}
