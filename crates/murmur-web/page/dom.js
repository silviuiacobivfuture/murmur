'use strict';
// Builds and updates the page. Views describe what should be shown; `morph`
// changes only what differs, so focus, scrolling and typed text survive updates.

const HANDLERS = ['onclick', 'oninput', 'onkeydown', 'onscroll', 'onfocus', 'onblur', 'onchange'];

function fill(element, props, kids) {
  for (const [name, value] of Object.entries(props || {})) {
    if (value === null || value === undefined || value === false) continue;
    if (HANDLERS.includes(name)) element[name] = value;
    else if (name === 'key') element.setAttribute('data-key', clean(value));
    else if (name === 'value') element.value = value;
    // The Content-Security-Policy forbids style attributes, but not this.
    else if (name === 'css') for (const [rule, to] of Object.entries(value)) element.style.setProperty(rule, to);
    else element.setAttribute(name, value === true ? '' : clean(value));
  }
  for (const kid of kids.flat(4)) {
    if (kid === null || kid === undefined || kid === false || kid === '') continue;
    element.append(kid instanceof Node ? kid : document.createTextNode(clean(kid)));
  }
  return element;
}

const h = (tag, props, ...kids) => fill(document.createElement(tag), props, kids);
const svg = (tag, props, ...kids) =>
  fill(document.createElementNS('http://www.w3.org/2000/svg', tag), props, kids);

function show(container, ...kids) {
  morphKids(container, h('div', null, ...kids));
}

function morph(live, next) {
  if (live.nodeType === Node.TEXT_NODE) {
    if (live.data !== next.data) live.data = next.data;
    return;
  }
  // Drawn before, and known to be the same.
  if (next.hasAttribute('data-kept')) return;
  for (const { name } of [...live.attributes]) {
    // The address of a picture is set after it was drawn.
    if (name !== 'style' && name !== 'src' && !next.hasAttribute(name)) live.removeAttribute(name);
  }
  for (const { name, value } of [...next.attributes]) {
    if (name !== 'style' && live.getAttribute(name) !== value) live.setAttribute(name, value);
  }
  if (live.style.cssText !== next.style.cssText) live.style.cssText = next.style.cssText;
  for (const name of HANDLERS) live[name] = next[name];
  if (live.nodeName === 'INPUT' || live.nodeName === 'TEXTAREA') {
    // The state follows every key, so this changes only what the page changed.
    if (live.value !== next.value) live.value = next.value;
    if (live.checked !== next.checked) live.checked = next.checked;
  } else morphKids(live, next);
}

function morphKids(live, next) {
  const keyOf = (node) => (node.getAttribute ? node.getAttribute('data-key') : null);
  const keyed = new Map();
  const plain = new Map();
  for (const node of live.childNodes) {
    const key = keyOf(node);
    if (key !== null) keyed.set(key, node);
    else if (plain.has(node.nodeName)) plain.get(node.nodeName).push(node);
    else plain.set(node.nodeName, [node]);
  }
  const kept = new Set();
  let place = live.firstChild;
  for (const node of [...next.childNodes]) {
    const key = keyOf(node);
    let match = key === null ? (plain.get(node.nodeName) || []).shift() : keyed.get(key);
    if (match && match.nodeName === node.nodeName && !kept.has(match)) morph(match, node);
    else match = node;
    kept.add(match);
    if (match === place) place = place.nextSibling;
    else live.insertBefore(match, place);
  }
  for (const old of [...live.childNodes]) if (!kept.has(old)) old.remove();
}
