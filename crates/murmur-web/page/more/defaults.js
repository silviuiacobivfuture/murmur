// Sets, changes or removes a default for new rooms, and chooses what protects a
// room that is made. What is typed is held only while the dialog is open.

// `change` is Set, Change or Remove.
const defaultEdit = (kept, change) => ({ kind: 'default', kept, change, current: '', fresh: '', repeated: '', failure: null, waiting: false, view: defaultView });
OVERLAY_FOCUS.default = ({ change }) => (change === 'Set' ? 'default-fresh' : 'default-current');

function defaultView(edit) {
  const { kept, change, current, fresh, repeated } = edit;
  const [, what, about] = FIRST_KEYS[kept];
  const asksNew = change !== 'Remove';
  const isShort = kept === 'password' && fresh.length < SHORTEST && { what: `At least ${SHORTEST} characters` };
  const differs = fresh !== repeated && { what: `The two new ${kept === 'pin' ? 'PINs' : 'passwords'} differ` };
  const missing = (edit.waiting && 'Working on it') || (change !== 'Set' && !current && `Enter the default ${what} until now`)
    || (asksNew && ((!fresh && `Enter the new default ${what}`) || (isShort || differs || {}).what));
  const reason = blocked() || missing || null;
  edit.submit = () => {
    if (reason) return;
    Object.assign(edit, { failure: null, waiting: true, current: '', fresh: '', repeated: '' });
    edit.sent = { kind: 'default', kept, change, path: 'asks/defaults', body: { ask: kept, new: asksNew ? fresh : null, current: change === 'Set' ? null : current } };
    act(edit.sent).then(loadDefaults);
  };
  const secret = (key, name, options) => checkedField(`default-${key}`, name, edit[key], (value) => { edit[key] = value; }, { type: 'password', autocomplete: 'off', ...options });
  return [
    overlayTitle(`${change} the default ${what}`),
    note(`${about} Rooms that are there keep theirs.`),
    change !== 'Set' && secret('current', `Default ${what} until now`),
    asksNew && [secret('fresh', `New default ${what}`, { wrong: (fresh && isShort) || null, help: 'murmur cannot show it again, so keep it somewhere safe.' }),
      secret('repeated', 'The same again', { wrong: (repeated && differs) || null })],
    edit.failure && h('div', { key: 'failure', role: 'alert' }, failureLines(edit.failure)),
    overlayButtons(button(change, edit.submit, { look: 'primary', blocked: reason })),
  ];
}

const FROMS = { default: ['LOCK', 'Default'], new: ['PENCIL_SIMPLE', 'New'], none: ['LOCK_OPEN', 'None'] };

// Where the password or PIN of a new room comes from: the default if there is one,
// as long as the Human chose nothing else.
function firstFrom(edit, kept) {
  const has = Boolean(state.defaults && state.defaults[kept]);
  const chosen = edit.from[kept];
  if ((chosen === undefined || chosen === 'default') && has) return 'default';
  if (kept === 'password') return 'new';
  return chosen === 'new' ? 'new' : 'none';
}

// The choice, and below it the fields for a new one.
function firstChoice(edit, kept, ...fields) {
  const [name, what, about] = FIRST_KEYS[kept];
  const has = Boolean(state.defaults && state.defaults[kept]);
  const now = firstFrom(edit, kept);
  const options = (kept === 'pin' ? ['default', 'new', 'none'] : ['default', 'new']).map((from) => [from, ...FROMS[from]]);
  return h('div', { key: `first ${kept}`, class: 'lines first' }, word(name, 'small medium'), note(about),
    segmented(name, options, now, (from) => {
      if (from !== 'default' || has) edit.from[kept] = from;
      draw();
    }),
    !has && note(`No default ${what} is set. You can set one in the settings.`),
    now === 'new' && fields,
    now === 'none' && note('Without one, nothing can pass without asking you. You can set one later.'));
}

Object.assign(CARD_TEXTS, {
  default: [({ kept }) => `The default ${FIRST_KEYS[kept][1]} is unchanged`, ({ kept, change }) => `The default ${FIRST_KEYS[kept][1]} is ${{ Set: 'set', Change: 'changed', Remove: 'removed' }[change]}`],
});
