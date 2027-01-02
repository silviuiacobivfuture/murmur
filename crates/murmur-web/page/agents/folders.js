// The folders in which agents can start on a machine, one by one. Each can go. One comes in
// by its path here, or with the start of an agent there, see `allow.js`.

function openFolders(machine) {
  const sheet = { kind: 'start-folders', view: startFoldersView, machine, place: null, failure: null, isBusy: false, typed: '', asks: false, password: '' };
  openOverlay(sheet);
  readFolders(sheet);
}

async function readFolders(sheet) {
  const place = await askFor(sheet, { ask: 'look', machine: sheet.machine }, () => readFolders(sheet));
  if (place) sheet.place = place;
  draw();
}

// All of them are sent as a whole, with the yes that is there.
async function keepFolders(sheet, folders, said) {
  const { machine, place } = sheet;
  if (sheet.isBusy || isClosed(place)) return;
  const body = { ask: 'permit', machine, allowed: true, parts: ['starts'], folders, ...(sheet.password && { password: sheet.password }) };
  // It is held no longer than needed.
  sheet.password = '';
  const done = await askFor(sheet, body, () => keepFolders(sheet, folders, said), 'asks/control');
  const wrong = done && done.parts.find(({ problem }) => problem);
  if (wrong) sheet.failure = wrong.problem;
  else if (done) {
    addDone(said);
    sheet.typed = '';
    await readFolders(sheet);
  }
  if (sheet.failure && ['proof.paused', 'proof.password', 'proof.wrong_password'].includes(sheet.failure.code)) {
    sheet.asks = true;
    wantFocus('folders-password');
  }
  draw();
}

// Whether it says by itself where it is, on Linux, a Mac or Windows.
const isPath = (typed) => /^(~$|~?[\\/]|[a-z]:[\\/])/i.test(typed);
const UNCLEAR = 'Begin with / or ~, so that the folder is clear';

// The field for one more folder, once it is known which there are.
function oneMore(sheet, reason) {
  const { machine, place: { folders: { any, list } } } = sheet;
  const folder = sheet.typed.trim();
  const wrong = (!folder && 'Type a folder first') || (!isPath(folder) && UNCLEAR) || (list.includes(folder) && 'This folder is there already') || (sheet.asks && !sheet.password && 'Type your murmur password');
  return !any && h('div', { key: 'one more', class: 'lines' },
    checkedField('folders-typed', 'Allow one more folder', sheet.typed, (value) => { sheet.typed = value; }, { hint: '~/projects/shop', help: `Agents can then start in it and in everything inside, on ${machine}.`, autocapitalize: 'off' }),
    sheet.asks && checkedField('folders-password', 'Murmur password', sheet.password, (value) => { sheet.password = value; }, { type: 'password', help: 'It goes with your yes, and is not kept.' }),
    line(button('Allow this folder', () => keepFolders(sheet, { any, list: [...list, folder] }, `Agents can start in ${oneLine(folder, 200)} on ${machine} now`), { id: 'folders-add', blocked: reason || wrong || null })));
}

function startFoldersView(sheet) {
  const { place, machine, failure, isBusy } = sheet;
  const reason = blocked() || (isBusy ? 'Asking the machine' : null);
  const lines = () => {
    if (isClosed(place)) return note(`${machine} does not start agents now. Allow it on the page of the machine first.`);
    const { any, list } = place.folders;
    return [
      note('Agents can always start in folders where your agents worked before.'),
      any && setting('Every folder', 'Agents can start everywhere on this machine.', button('Turn off', () => keepFolders(sheet, { any: false, list }, `Agents cannot start in every folder of ${machine} any more`), { id: 'folders-any', 'aria-label': 'Turn off: every folder', blocked: reason })),
      list.map((folder) => setting(homely(sheet, folder), 'And everything in it.', button('Remove', () => keepFolders(sheet, { any, list: list.filter((one) => one !== folder) }, `Agents cannot start in ${folder} any more`), { 'aria-label': `Remove ${folder}`, blocked: reason }))),
      !any && !list.length && note('You allowed no other folder.'),
      note('Agents that run now go on.'),
      oneMore(sheet, reason),
    ];
  };
  return [
    overlayTitle(`Where agents can start on ${machine}`),
    h('div', { key: 'folders', class: 'scroll lines' }, place ? lines() : !failure && note('Asking the machine')),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure), !place && line(button('Try again', () => readFolders(sheet), { id: 'folders-again', blocked: reason }))),
    h('div', { key: 'end', class: 'line ends' }, button('Close', closeOverlay, { id: 'confirm-cancel' })),
  ];
}
