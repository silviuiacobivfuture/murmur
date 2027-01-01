// Names while one writes: `@` offers agents and groups, `#` the open tasks.

const MOST_OFFERED = 6;

// The word before the cursor, if it begins with one of the two signs.
function wordBefore(field) {
  const before = field.value.slice(0, field.selectionStart);
  const [, sign, letters] = /(?:^|[\s(])([@#])([\p{L}\p{N}@-]{0,40})$/u.exec(before) || [];
  return sign && field.selectionStart === field.selectionEnd ? { sign, letters, from: before.length - letters.length - 1, until: before.length } : null;
}

function offeredFor({ sign, letters }) {
  if (sign === '@') {
    return recipients().filter((who) => contains(letters, who, titleOf(who))).slice(0, MOST_OFFERED)
      .map((who) => ({ name: titleOf(who), about: isGroup(who) ? aboutGroup(who) : [who, lookOf(who).person && `of ${lookOf(who).person}`].filter(Boolean).join(' '), put: who, look: lookOf(who) }));
  }
  return openTasks().filter(({ key, title }) => contains(letters, key, title)).slice(0, MOST_OFFERED)
    .map(({ key, title }) => ({ name: key, about: oneLine(title, 80), put: `#${key}`, icon: 'CHECK_SQUARE' }));
}

function offerNames(to, field) {
  const found = wordBefore(field);
  const offered = found ? offeredFor(found) : [];
  talk.names = offered.length ? { ...found, to, offered, chosen: 0 } : null;
}

function putName(one, field, change) {
  const { from, until } = talk.names;
  const text = `${field.value.slice(0, from)}${one.put} ${field.value.slice(until).trimStart()}`;
  talk.names = null;
  field.value = text;
  field.setSelectionRange(from + one.put.length + 1, from + one.put.length + 1);
  change(text);
  field.focus();
}

// Returns whether the key was for the names.
function nameKey(event, change) {
  const { names } = talk;
  if (!names) return false;
  const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (by) names.chosen = (names.chosen + by + names.offered.length) % names.offered.length;
  else if (['Enter', 'Tab'].includes(event.key) && isPlain(event) && !event.shiftKey) putName(names.offered[names.chosen], event.target, change);
  else if (event.key === 'Escape') talk.names = null;
  else return false;
  event.preventDefault();
  event.stopPropagation();
  draw();
  return true;
}

const namesOffered = (to, id, change) => isWriting && talk.names && talk.names.to === to && h('div', { key: 'names', class: 'names', role: 'listbox', 'aria-label': 'Names' },
  talk.names.offered.map((one, index) => h('button', {
    key: one.put, type: 'button', role: 'option', 'aria-selected': String(index === talk.names.chosen), class: `row ${one.look ? one.look.paint : ''} ${index === talk.names.chosen ? 'selected' : ''}`,
    onclick: () => putName(one, document.getElementById(id), change),
  }, one.look ? whoIcon(one.look, 18) : icon(one.icon, 18), h('span', { class: 'lines grow' }, word(one.name, `medium ${one.look ? 'who-name' : ''}`), one.about !== one.name && faint(one.about)))));
