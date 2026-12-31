'use strict';
// Builds and updates the page. Views describe what should be shown; `morph`
// changes only what differs, so focus, scrolling and typed text survive updates.

const HANDLERS = ['onclick', 'oninput', 'onkeydown', 'onscroll', 'onfocus', 'onblur', 'onchange'];

function fill(element, props, kids) {
  for (const [name, value] of Object.entries(props || {})) {
    if (value === null || value === undefined || value === false) continue;
    if (HANDLERS.includes(name)) {
      element[name] = value;
      element.isHeard = true;
    } else if (name === 'key') element.setAttribute('data-key', clean(value));
    else if (name === 'value') element.value = value;
    // The Content-Security-Policy forbids style attributes, but not this.
    else if (name === 'css') {
      for (const [rule, to] of Object.entries(value)) element.style.setProperty(rule, to);
      element.isStyled = true;
    } else element.setAttribute(name, value === true ? '' : clean(value));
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

// While the page is drawn, see `render`.
let isDrawing = false;

// A part that is only built if it looks different now. `sign` holds all that
// decides how it looks and what its buttons do. What `make` returns has the same
// tag and key.
function part(tag, key, sign, make) {
  if (!isDrawing) return make();
  const stub = tag === 'svg' ? svg(tag) : document.createElement(tag);
  stub.setAttribute('data-key', clean(key));
  stub.setAttribute('data-later', '');
  stub.later = { sign, make };
  return stub;
}

function build({ later: { sign, make } }) {
  const made = make();
  made.sign = sign;
  return made;
}

// Builds all that is left out in something new.
function complete(node) {
  const whole = node.later ? build(node) : node;
  if (whole.querySelectorAll) {
    for (const stub of whole.querySelectorAll('[data-later]')) stub.replaceWith(complete(stub));
  }
  return whole;
}

function show(container, ...kids) {
  const { activeElement: active } = document;
  morphKids(container, h('div', null, ...kids));
  // Something that takes another place loses the focus.
  if (active && active !== document.activeElement && container.contains(active)) active.focus({ preventScroll: true });
}

function morph(live, wanted) {
  if (live.nodeType === Node.TEXT_NODE) {
    if (live.data !== wanted.data) live.data = wanted.data;
    return;
  }
  // Drawn before, and known to be the same.
  const { sign } = wanted.later || wanted;
  if (sign !== undefined && live.sign === sign) return;
  const next = wanted.later ? build(wanted) : wanted;
  if (next.hasAttribute('data-kept')) return;
  if (live.sign !== next.sign) live.sign = next.sign;
  // The names alone are much quicker than the attributes themselves.
  const names = next.getAttributeNames();
  for (const name of names) {
    const value = next.getAttribute(name);
    if (live.getAttribute(name) !== value) live.setAttribute(name, value);
  }
  const old = live.getAttributeNames();
  if (old.length > names.length) {
    for (const name of old) {
      // The address of a picture is set after it was drawn.
      if (name !== 'style' && name !== 'src' && !next.hasAttribute(name)) live.removeAttribute(name);
    }
  }
  if (live.isStyled || next.isStyled) {
    if (live.style.cssText !== next.style.cssText) live.style.cssText = next.style.cssText;
    live.isStyled = next.isStyled;
  }
  if (live.isHeard || next.isHeard) {
    for (const name of HANDLERS) if (live[name] !== next[name]) live[name] = next[name];
    live.isHeard = next.isHeard;
  }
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
  for (const node of [...next.childNodes]) {
    const key = keyOf(node);
    let match = key === null ? (plain.get(node.nodeName) || []).shift() : keyed.get(key);
    if (match && match.nodeName === node.nodeName && !kept.has(match)) morph(match, node);
    else match = complete(node);
    kept.add(match);
  }
  // What stays keeps its place, so that nothing else has to be moved.
  for (const old of [...live.childNodes]) if (!kept.has(old)) old.remove();
  let place = live.firstChild;
  for (const node of kept) {
    if (node === place) place = place.nextSibling;
    else live.insertBefore(node, place);
  }
}
