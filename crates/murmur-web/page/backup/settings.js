// Backups in the settings of this machine, and the way to say that a machine is lost.

const backups = { state: null, failure: null, at: 0, busy: false };
// How long the list counts.
const BACKUPS_FRESH = 30000;

async function loadBackups() {
  Object.assign(backups, { busy: true, at: Date.now() });
  try {
    Object.assign(backups, { state: await call('asks/backup', { ask: 'show' }), failure: null });
  } catch (failure) {
    backups.failure = failure;
  }
  backups.busy = false;
  draw();
}

const openBackup = (what, more) => openWithPin(backupSheet(what, more));

function backupSettings() {
  if (!backups.busy && Date.now() - backups.at > BACKUPS_FRESH) setTimeout(loadBackups);
  const reason = whyNotManage();
  const { state: known, failure } = backups;
  return block({ key: 'backup', class: 'state-lines' },
    setting('Backup', 'Your rooms, messages, settings and texts. It has a password of its own.', button('Make a backup', () => openBackup('make'), { id: 'backup-make', look: 'primary', blocked: reason })),
    reason && reason !== blocked() && note(`${reason}.`),
    known ? [automaticLines(known, reason),
      setting('Restore', 'On this computer or a new one. First you see what is in the backup.', button('Choose', () => openBackup('restore'), { id: 'backup-restore', blocked: reason, 'aria-label': 'Choose a backup to bring back' })),
      backupFiles(known.files, reason)]
      : failure ? [failureLines(failure), line(button('Try again', loadBackups, { blocked: blocked() }))] : faint('Looking for the backups'));
}

function automaticLines(known, reason) {
  const { auto: { on }, problem } = known;
  const mark = !on ? badge('CLOCK', 'Off', 'plain') : problem ? badge('WARNING', 'Does not work', 'warn') : badge('CHECK', 'On', 'good');
  return [
    stateLine('Automatic backups', mark, button(on ? 'Change' : 'Turn on', () => openBackup('auto'), { id: 'backup-auto', blocked: reason, 'aria-label': on ? 'Change the automatic backups' : 'Turn on automatic backups' })),
    on && problem && failureLines(problem),
    stateOfBackups(known).map((words) => note(words)),
  ];
}

function backupFiles(files, reason) {
  if (!files.length) return note('No backup is on this machine yet.');
  return [h('h3', { key: 'files', class: 'medium' }, 'Backups on this machine'), files.map(({ file, bytes, at, of }) => {
    const whose = of ? `, of ${of}` : '';
    return h('div', { key: file }, setting(exact(at), `${size(bytes)}${whose}. ${file}`, button('Restore', () => openBackup('restore', { file }), { small: true, blocked: reason, 'aria-label': `Restore the backup of ${exact(at)}${whose}` })));
  })];
}

// On the page of a machine of the Human, which is not the one that serves the page.
const lostLine = ({ name }) => setting('This machine is lost', 'It was stolen or does not come back. It leaves all your rooms in one step.',
  button('It is lost', () => openBackup('lost', { lost: name }), { id: 'machine-lost', look: 'danger', blocked: whyNotManage(), 'aria-label': `This machine is lost: ${name}` }));
