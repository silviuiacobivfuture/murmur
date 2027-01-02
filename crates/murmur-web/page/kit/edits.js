// Values that are changed where they are shown, and fields that check what is
// typed while it is typed.

// A field with its name above. `wrong` is null, or { what, why, instead }: what
// is wrong, why, and a text that would be right. What was typed always stays.
// Options: help (shown while nothing is wrong), hint, and what `field` takes.
function checkedField(id, label, value, change, options = {}) {
  const { wrong, help, hint = '', ...more } = options;
  // An empty field is not yet a mistake.
  const isBad = Boolean(wrong && value.trim());
  return h('div', { key: `checked ${id}`, class: 'checked' },
    h('label', { for: id, class: 'small medium' }, label),
    h('div', { class: isBad ? 'is-wrong' : '' }, field(id, hint, value, change, {
      'aria-label': label, 'aria-invalid': isBad ? 'true' : null, 'aria-describedby': `${id}-said`, ...more,
    })),
    // It is always there, so that screen readers notice when it changes.
    h('div', { id: `${id}-said`, class: 'said-below', 'aria-live': 'polite' }, wrong
      ? [
        h('p', { class: isBad ? 'line small bad' : 'small soft' }, isBad && icon('WARNING_CIRCLE', 14, 'own'), h('span', null, wrong.what)),
        h('p', { class: 'small soft' }, wrong.why),
      ]
      : help && h('p', { class: 'small soft' }, help)),
    wrong && wrong.instead && h('div', { class: 'line' }, button(`Use ${wrong.instead}`, () => {
      change(wrong.instead);
      wantFocus(id);
    }, { id: `${id}-instead`, small: true, icon: 'CHECK' })));
}

// What is being written, by the row it belongs to.
const edits = new Map();

function startEdit(id, value) {
  edits.set(id, value);
  wantFocus(`${id}-field`);
}

function endEdit(id) {
  edits.delete(id);
  wantFocus(`${id}-edit`);
}

// "Other" below the usual choices opens this field with `startEdit`. `read` gives the
// value of a text, or null if it is none.
const typedRow = (id, name, help, read, save) => edits.has(id) && valueRow(id, name, '', {
  help, check: (text) => (read(text) === null ? { what: help, why: '' } : null), save: (text) => save(read(text)), blocked: blocked(),
});
const wholeNumber = (text, most) => (/^\d{1,5}$/.test(text) && Number(text) <= most ? Number(text) : null);

// A name, its value and a button to change it there. Options: save (gets the new
// text), check (gives what is wrong with a text, see above), about (who wrote it
// and when), back ({ label, run }, such as "Put back"), none (said if it is
// empty), help, hint, isLong (several lines) and blocked.
function valueRow(id, name, value, options) {
  const { save, check = () => null, about, back, none = 'Not set', help, hint, isLong, blocked: reason } = options;
  const typed = edits.get(id);
  if (typed === undefined) {
    return h('div', { key: id, class: 'value', role: 'group', 'aria-label': name },
      h('span', { class: 'value-name soft' }, name),
      h('div', { class: 'grow lines' }, h('p', { class: value ? 'text' : 'faint' }, value || none),
        (about || back) && h('div', { class: 'line wraps' }, about && h('span', { class: 'faint' }, about),
          back && button(back.label, back.run, { look: 'bare', small: true, blocked: reason, 'aria-label': `${back.label}: ${name}` }))),
      save && button('Edit', () => startEdit(id, value), { id: `${id}-edit`, icon: 'PENCIL_SIMPLE', small: true, blocked: reason, 'aria-label': `Edit ${name}` }));
  }
  const text = typed.trim();
  const wrong = check(text);
  const finish = () => {
    if (reason || wrong) return;
    endEdit(id);
    if (text !== value) save(text);
  };
  const change = (next) => {
    edits.set(id, next);
    draw();
  };
  const onkeydown = (event) => {
    if (event.isComposing) return;
    const isSave = event.key === 'Enter' && (!isLong || pressedCommand(event));
    if (!isSave && event.key !== 'Escape') return;
    // Neither the page nor a dialog around it may act on it as well.
    event.preventDefault();
    event.stopPropagation();
    if (isSave) finish();
    else endEdit(id);
  };
  return h('div', { key: id, class: 'value editing', role: 'group', 'aria-label': name },
    isLong
      ? h('label', { class: 'checked' }, h('span', { class: 'small medium' }, name),
        h('span', { class: 'well field long-field' }, h('textarea', {
          id: `${id}-field`, rows: 4, value: typed, placeholder: hint, oninput: (event) => change(event.target.value), onkeydown,
        })), h('span', { class: `small ${wrong ? 'bad' : 'soft'}`, 'aria-live': 'polite' }, wrong ? wrong.what : help))
      : checkedField(`${id}-field`, name, typed, change, { wrong, help, hint, onkeydown }),
    h('div', { class: 'line ends' }, button('Cancel', () => endEdit(id)),
      button('Save', finish, { look: 'primary', blocked: reason || (wrong && wrong.what), tip: isLong ? 'Save (Ctrl+Enter)' : 'Save (Enter)' })));
}
