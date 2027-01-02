// What is asked about backups: a new one, the automatic ones, one to bring back, and a
// machine that is lost. What is typed is held only while this is open.

// `what` is make, auto, restore or lost.
function backupSheet(what, more) {
  const { state: known } = backups;
  const auto = known ? known.auto : {};
  const sheet = {
    kind: 'backup', what, file: what === 'auto' ? auto.folder || '' : '', secret: '', repeated: '', password: '', others: '', address: '', on: true, copies: Boolean(auto.copies), files: what === 'auto' && Boolean(auto.files), renews: !(known && known.has_secret),
    machine: thisMachine(), areLost: null, named: new Set(), preview: null, found: null, done: null, failure: null, waiting: false, view: backupView, isSheet: true, ...more,
  };
  if (what === 'lost') lookLost(sheet);
  return sheet;
}
const lookLost = (sheet) => askBackup(sheet, 'look_lost', { ask: 'look_lost', machine: sheet.lost }, (found) => { sheet.found = found; });

const BACKUP_TEXTS = {
  look_lost: ['What this machine has is not known', null],
  lost: ['The machine was not removed', 'The machine left all your machines and rooms'],
  make: ['No backup was made', 'The backup is ready'],
  auto: ['The automatic backups are unchanged', 'The automatic backups are changed'],
  look: ['The backup was not read', null],
  restore: ['The backup was not brought back', 'The backup is back'],
};

// A large one can take some minutes.
const BACKUP_PATIENCE = 30 * 60 * 1000;

// The answer belongs to the sheet. If that was closed, it is told as any other result.
async function askBackup(sheet, ask, body, then) {
  Object.assign(sheet, { failure: null, waiting: true });
  const [failed, succeeded] = BACKUP_TEXTS[ask];
  const isOpen = () => state.overlay === sheet;
  try {
    const reply = await call('asks/backup', body, BACKUP_PATIENCE);
    backups.at = 0;
    if (isOpen() || !succeeded) then(reply);
    else addDone(succeeded);
  } catch (failure) {
    if (isOpen() || !succeeded) Object.assign(sheet, { failure });
    else addProblem(failed, failure);
  }
  sheet.waiting = false;
  await load();
  draw();
}

const isWholePath = (typed) => /^(\/|[a-z]:[\\/]|\\\\)/i.test(typed.trim());
const WHOLE_PATH = 'Type the whole path, from / or C:\\ on';
const noPassword = ({ password }) => (password ? null : 'Enter your murmur password first');
const noNewSecret = ({ secret, repeated }) => (secret.length < SHORTEST ? `At least ${SHORTEST} characters for the backup` : secret !== repeated ? 'The two passwords differ' : null);

// What would be sent, or the first thing that is wrong or missing.
const BACKUP_ASKS = {
  make: (sheet) => [(sheet.file.trim() && !isWholePath(sheet.file) && WHOLE_PATH) || noNewSecret(sheet) || noPassword(sheet), 'make',
    { ask: 'make', file: sheet.file.trim() || null, secret: sheet.secret, files: sheet.files, password: sheet.password }, (done) => { sheet.done = done; }],
  auto: (sheet) => [(sheet.file.trim() && !isWholePath(sheet.file) && WHOLE_PATH) || (sheet.on && sheet.renews && noNewSecret(sheet)) || noPassword(sheet), 'auto',
    { ask: 'auto', settings: { on: sheet.on, folder: sheet.file.trim() || undefined, copies: sheet.copies, files: sheet.files }, secret: sheet.on && sheet.renews ? sheet.secret : null, password: sheet.password },
    () => { state.overlay = null; addDone(BACKUP_TEXTS.auto[1]); }],
  restore: (sheet) => {
    const { file, secret, preview } = sheet;
    const missing = (!file.trim() && 'Type where the backup is') || (!isWholePath(file) && WHOLE_PATH) || (!secret && 'Enter the password of the backup first');
    if (!preview) return [missing, 'look', { ask: 'look', file: file.trim(), secret }, (found) => { sheet.preview = found; }];
    const wrong = wrongName('machine', sheet.machine);
    return [missing || noWay(sheet) || (wrong && wrong.what) || (preview.has_password && noPassword(sheet)), 'restore',
      { ask: 'restore', file: file.trim(), secret, machine: sheet.machine.trim(), how: wayBack(sheet), password: preview.has_password ? sheet.password : null },
      (done) => Object.assign(sheet, { done, secret: '' })];
  },
  lost: (sheet) => [(!sheet.found && 'murmur does not know yet what that means') || noPassword(sheet), 'lost', { ask: 'lost', machine: sheet.lost, password: sheet.password }, (done) => { sheet.done = done; }],
};

// Another machine that answers has all that is newer, so to log in there is the usual way.
function noWay(sheet) {
  const { preview: { there }, areLost, named, others } = sheet;
  if (isTyped(sheet)) return !throughOf(sheet.address) ? 'This is no address' : others ? null : 'Enter the password of the other machines first';
  if (!there) return null;
  if (areLost === null) return 'Choose what the other machines are first';
  const missing = areLost && there.machines.find((name) => !named.has(name));
  if (missing) return `Confirm first that ${missing} is lost`;
  return !areLost && !others ? 'Enter the password of the other machines first' : null;
}
// What was typed counts more than what murmur found.
const isTyped = ({ address, areLost }) => areLost !== true && Boolean((address || '').trim());
const isAlone = (sheet) => !isTyped(sheet) && (!sheet.preview.there || sheet.areLost === true);
const wayBack = (sheet) => (isAlone(sheet) ? { alone: { lost: sheet.preview.there ? sheet.preview.there.machines : [] } } : { through: { through: isTyped(sheet) ? throughOf(sheet.address) : sheet.preview.there.address, password: sheet.others } });

const BACKUP_TITLES = {
  make: ({ done }) => (done ? ['The backup is ready'] : ['Make a backup', 'Make the backup']),
  auto: () => ['Automatic backups', 'Save'],
  restore: ({ done, preview }) => (done ? ['The backup is back'] : ['Restore', preview ? 'Bring it back' : 'Show what is in it']),
  lost: ({ done, lost }) => (done ? [`${lost} is removed`] : [`Is ${lost} lost?`, 'It is lost']),
};

function backupView(sheet) {
  const { what, done, failure, waiting } = sheet;
  const [title, label] = BACKUP_TITLES[what](sheet);
  const [missing, ask, body, then] = BACKUP_ASKS[what](sheet);
  const reason = blocked() || (waiting ? 'Working on it' : missing) || null;
  sheet.submit = () => {
    if (done || reason) return;
    // To bring one back needs the password that showed it.
    Object.assign(sheet, { password: '', others: '', repeated: '', secret: what === 'restore' ? sheet.secret : '' });
    askBackup(sheet, ask, body, then);
    draw();
  };
  const isGone = what === 'lost' && done;
  return [
    overlayTitle(title),
    h('div', { key: 'fields', class: 'scroll ask-about' }, done ? BACKUP_DONE[what](sheet) : BACKUP_FIELDS[what](sheet),
      failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure),
        what === 'lost' && !found && line(button('Try again', () => lookLost(sheet), { blocked: blocked() || (waiting ? 'murmur looks now' : null) })))),
    !done && h('p', { key: 'on', class: 'line soft' }, icon('DESKTOP'), h('span', null, waiting ? 'Working on it. This can take some minutes.' : `This is done on ${thisMachine()}.`)),
    done ? h('div', { class: 'line ends' }, button(isGone ? 'Close' : 'Done', closeOverlay, { look: isGone ? undefined : 'primary' }), isGone && button('Change the password', choosePasswordNow, { look: 'primary' }))
      : overlayButtons(button(label, sheet.submit, { look: what === 'lost' ? 'danger' : 'primary', blocked: reason })),
  ];
}
const choosePasswordNow = () => withScript(lazy, ({ roomEdit }) => openWithPin(roomEdit('password')));
