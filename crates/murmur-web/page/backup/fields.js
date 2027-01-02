// The fields of each sheet about backups, and what it says once that is done.

const backupText = (sheet, key, label, options) => checkedField(`backup-${key}-field`, label, sheet[key], (value) => { sheet[key] = value; }, options);
const backupSecret = (sheet, key, label, wrong = null) => backupText(sheet, key, label, { type: 'password', autocomplete: 'off', wrong: sheet[key] && wrong ? { what: wrong } : null });
const backupPlace = (sheet, label, hint) => backupText(sheet, 'file', label, { hint, wrong: sheet.file.trim() && !isWholePath(sheet.file) ? { what: WHOLE_PATH } : null });
const backupCheck = (id, label, isOn, change) => h('label', { key: id, class: 'line permission' }, h('input', {
  type: 'checkbox', id: `backup-${id}`, checked: isOn, onchange: (event) => {
    change(event.target.checked);
    draw();
  },
}), word(label));
const flag = (sheet, key, label) => backupCheck(key, label, sheet[key], (isOn) => { sheet[key] = isOn; });

const newSecretFields = (sheet) => [
  note('The backup gets a password of its own. Keep it where this machine is not. murmur cannot find it again.'),
  backupSecret(sheet, 'secret', 'New password of the backup', sheet.secret.length < SHORTEST && `At least ${SHORTEST} characters`),
  backupSecret(sheet, 'repeated', 'The same again', sheet.repeated !== sheet.secret && 'The two passwords differ'),
];

const BACKUP_FIELDS = {
  make: (sheet) => [
    note(`One file with your rooms, messages, logs, settings, templates, texts and Plane accounts on ${thisMachine()}.`),
    newSecretFields(sheet),
    backupPlace(sheet, 'File or folder, if it is not the usual one', backups.state ? backups.state.folder : ''),
    flag(sheet, 'files', 'With sent and received files'),
    backupSecret(sheet, 'password', 'Murmur password'),
  ],
  auto: (sheet) => [
    flag(sheet, 'on', 'Make a backup each day'),
    sheet.on ? [
      note('murmur keeps those of 7 days, then one each week for 4 weeks.'),
      backupPlace(sheet, 'Folder, if it is not the usual one', '/media/disk/backups'),
      flag(sheet, 'copies', 'Keep a copy on your other machines too'),
      flag(sheet, 'files', 'With sent and received files'),
      backups.state && backups.state.has_secret && flag(sheet, 'renews', 'New password for the backups from now on'),
      sheet.renews && newSecretFields(sheet),
    ] : note('The backups that are there stay.'),
    backupSecret(sheet, 'password', 'Murmur password'),
  ],
  restore: (sheet) => (sheet.preview ? bringFields(sheet) : [
    note('First murmur shows what is in the backup and what it changes. Nothing changes before you say yes.'),
    backupPlace(sheet, `Path of the backup on ${thisMachine()}`, '/home/ann/desk.murmur-backup'),
    backupSecret(sheet, 'secret', 'Password of the backup'),
  ]),
  lost: (sheet) => (!sheet.found ? !sheet.failure && faint('Looking for what only this machine has') : [
    told(lostWords(sheet.found)),
    note(`This cannot be undone. ${sheet.lost} cannot come back by itself, also not with an old backup.`),
    backupSecret(sheet, 'password', 'Murmur password'),
  ]),
};

function bringFields(sheet) {
  const { preview, areLost, named } = sheet;
  const { there } = preview;
  return [
    told(previewWords(preview, !isAlone(sheet))),
    there && h('div', { key: 'there', class: 'lines' },
      note(`Some of your machines answer: ${there.machines.join(', ')}. What do you want?`),
      segmented('backup-way', [[false, null, 'Log in through them'], [true, null, 'They are lost']], areLost, (chosen) => {
        sheet.areLost = chosen;
        draw();
      }),
      areLost === false && note('This machine gets the rooms from there, with all that is newer.'),
      areLost && [note('The rooms go on here without them. Each of these machines leaves your rooms.'),
        there.machines.map((name) => backupCheck(`lost-${name}`, `${name} is lost`, named.has(name), (isLost) => (isLost ? named.add(name) : named.delete(name))))]),
    areLost !== true && backupText(sheet, 'address', 'Address of one of your machines', {
      hint: '100.64.0.7', help: 'Only to log in through a machine that murmur did not find. You can leave it empty.',
      wrong: isTyped(sheet) && !throughOf(sheet.address) ? { what: 'This is no address', why: 'It looks like 100.64.0.7' } : null,
    }),
    backupText(sheet, 'machine', 'Name of this machine', { wrong: sheet.machine.trim() ? wrongName('machine', sheet.machine) : null }),
    preview.has_password && [note('murmur makes a backup of this machine first. It gets the same password.'), backupSecret(sheet, 'password', 'Murmur password of this machine')],
    ((there && areLost === false) || isTyped(sheet)) && backupSecret(sheet, 'others', 'Murmur password of the other machines'),
  ];
}

const BACKUP_DONE = {
  make: ({ done }) => [
    badge('CHECK_CIRCLE', size(done.bytes), 'good'), note(done.file), note(hasWords(done.has)),
    note('Keep it on another computer or disk too. Without its password nobody can open it, and murmur cannot find the password.'),
  ],
  auto: () => null,
  restore: (sheet) => [
    sheet.done.rooms.length > 0 && badge('CHECK_CIRCLE', sheet.done.rooms.join(', '), 'good'),
    note('murmur opens its data again now.'),
    restoredWords(sheet.done, isAlone(sheet)).map((words) => note(words)),
  ],
  // The password is the next question, if somebody else has the machine.
  lost: ({ lost, done: { missed = [] } }) => [
    badge('CHECK_CIRCLE', `${lost} left all your machines and rooms`, 'good'),
    missed.map((room) => note(`In the room ${room} a machine has the same name, and murmur does not know if it is this one. If it is, open that room and remove it there.`)),
    note(`If somebody else may have ${lost}, change your password now. They can try to guess the one of now, without limits.`),
  ],
};
