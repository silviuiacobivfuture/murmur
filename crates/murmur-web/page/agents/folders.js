// The folders in which agents can start on a machine, one by one. Each can go. One comes in
// with the start of an agent there, see `allow.js`.

function openFolders(machine) {
  const sheet = { kind: 'start-folders', view: startFoldersView, machine, place: null, failure: null, isBusy: false };
  openOverlay(sheet);
  readFolders(sheet);
}

async function readFolders(sheet) {
  const place = await askFor(sheet, { ask: 'look', machine: sheet.machine }, () => readFolders(sheet));
  if (place) sheet.place = place;
  draw();
}

// What is left is sent as a whole, with the yes that is there. It never opens more.
async function keepFolders(sheet, folders, said) {
  const { machine, place } = sheet;
  if (sheet.isBusy || isClosed(place)) return;
  const body = { ask: 'permit', machine, allowed: true, parts: ['starts'], folders };
  const done = await askFor(sheet, body, () => keepFolders(sheet, folders, said), 'asks/control');
  const wrong = done && done.parts.find(({ problem }) => problem);
  if (wrong) sheet.failure = wrong.problem;
  else if (done) {
    addDone(said);
    await readFolders(sheet);
  }
  draw();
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
      note('To allow one more, start an agent in it. Agents that run now go on.'),
    ];
  };
  return [
    overlayTitle(`Where agents can start on ${machine}`),
    h('div', { key: 'folders', class: 'scroll lines' }, place ? lines() : !failure && note('Asking the machine')),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure), !place && line(button('Try again', () => readFolders(sheet), { id: 'folders-again', blocked: reason }))),
    h('div', { key: 'end', class: 'line ends' }, button('Close', closeOverlay, { id: 'confirm-cancel' })),
  ];
}
