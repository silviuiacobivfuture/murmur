'use strict';
// Builds and updates the page. Views describe what should be shown; `morph`
// changes only what differs, so focus, scrolling and typed text survive updates.

const HANDLERS = ['onclick', 'onchange', 'onsubmit', 'oninput'];

// Removes control characters, and those that reorder or hide text. Everything
// shown passes through here, since most of it comes from other machines.
function clean(text) {
  return String(text).replace(
    /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u200b\u200e\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g, '');
}

function fill(element, props, kids) {
  for (const [name, value] of Object.entries(props || {})) {
    if (value === null || value === undefined || value === false) continue;
    if (HANDLERS.includes(name)) element[name] = value;
    else if (name === 'key') element.setAttribute('data-key', clean(value));
    else element.setAttribute(name, value === true ? '' : clean(value));
  }
  for (const kid of kids.flat(3)) {
    if (kid === null || kid === undefined || kid === false) continue;
    element.append(kid instanceof Node ? kid : document.createTextNode(clean(kid)));
  }
  return element;
}

function h(tag, props, ...kids) {
  return fill(document.createElement(tag), props, kids);
}

function svg(tag, props, ...kids) {
  return fill(document.createElementNS('http://www.w3.org/2000/svg', tag), props, kids);
}

function show(container, ...kids) {
  const next = h('div', null, ...kids);
  morphKids(container, next);
}

function morph(live, next) {
  if (live.nodeType === Node.TEXT_NODE) {
    if (live.data !== next.data) live.data = next.data;
    return;
  }
  for (const { name } of [...live.attributes]) {
    // The user opens and closes these, not the page.
    const own = name === 'open' && live.nodeName === 'DETAILS';
    if (!next.hasAttribute(name) && !own) live.removeAttribute(name);
  }
  for (const { name, value } of [...next.attributes]) {
    if (live.getAttribute(name) !== value) live.setAttribute(name, value);
  }
  for (const name of HANDLERS) live[name] = next[name];
  if (live.nodeName === 'INPUT' && live.type !== 'text') live.checked = next.checked;
  if (live.nodeName !== 'TEXTAREA') morphKids(live, next);
}

function morphKids(live, next) {
  const keyOf = (node) => (node.getAttribute ? node.getAttribute('data-key') : null);
  const keyed = new Map();
  const plain = [];
  for (const node of [...live.childNodes]) {
    const key = keyOf(node);
    if (key === null) plain.push(node);
    else keyed.set(key, node);
  }
  let place = live.firstChild;
  for (const node of [...next.childNodes]) {
    const key = keyOf(node);
    let match = null;
    if (key !== null) {
      match = keyed.get(key) || null;
      if (match) keyed.delete(key);
    } else {
      const at = plain.findIndex((old) => old.nodeName === node.nodeName);
      if (at >= 0) match = plain.splice(at, 1)[0];
    }
    if (match && match.nodeName === node.nodeName) morph(match, node);
    else match = node;
    if (match === place) place = place.nextSibling;
    else live.insertBefore(match, place);
  }
  for (const old of [...plain, ...keyed.values()]) old.remove();
}
