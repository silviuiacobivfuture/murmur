// Roles as chips, and the steps to set something up.

// Roles that are only shown.
const roleChips = (names) => h('span', { class: 'chips', role: 'list', 'aria-label': 'Roles' },
  names.map((name) => h('span', { key: name, class: 'chip', role: 'listitem' }, word(name))));

// Roles to choose from, any number of them. `change` gets the name and whether
// it is chosen now. `who` is whose roles they are.
const roleChoice = (id, who, names, chosen, change) => h('div', { class: 'chips', role: 'group', 'aria-label': `Roles of ${who}` },
  names.map((name) => {
    const isOn = chosen.includes(name);
    const reason = blocked();
    return h('button', {
      key: name, type: 'button', id: `${id}-${name}`, class: `chip ${isOn ? 'chosen' : ''}`, 'aria-pressed': String(isOn),
      'aria-disabled': reason ? 'true' : null, 'data-tip': reason, 'data-why': reason ? '' : null, onclick: reason ? null : () => change(name, !isOn),
      // The sign shows it without relying on the colour.
    }, icon(isOn ? 'CHECK' : 'PLUS', 14, 'own'), word(name));
  }));

const STEP_SIGNS = { done: ['CHECK_CIRCLE', 'good', 'Done'], failed: ['WARNING_CIRCLE', 'bad', 'Problem'], optional: ['CIRCLE_DASHED', 'plain'] };

// Each step is { title, is, said, body }, where `is` is done, now, failed, later, open
// (not its turn, but it can be done already) or optional, `said` a few words on how it went, and `body` its controls.
const steps = (name, list) => h('ol', { class: 'steps', 'aria-label': name }, list.map(({ title, is, said, body }, index) => {
  const [glyph, tone, state] = STEP_SIGNS[is] || [];
  const isNow = is === 'now' || is === 'failed';
  return h('li', { key: title, class: `step ${is}`, 'aria-current': isNow ? 'step' : null },
    glyph ? icon(glyph, 20, tone) : h('span', { class: 'step-number', 'aria-hidden': 'true' }, String(index + 1)),
    h('div', { class: 'grow lines' },
      h('div', { class: 'line wraps' }, h('h3', { class: is === 'later' ? 'soft' : 'medium' }, title),
        state && h('span', { class: 'hidden' }, state),
        said && h('span', { class: `small ${is === 'failed' ? 'bad' : 'soft'}` }, said)),
      // What comes later is not yet to be filled in.
      is !== 'later' && body));
}));
