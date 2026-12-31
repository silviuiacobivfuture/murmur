// The yes for starting agents on a machine, with what it means before the PIN, and the
// folders of a machine.

function beginAllow(sheet, folder) {
  sheet.allow = { folder, any: false, pin: '', before: '', password: '', asks: null };
  sheet.failure = null;
  draw();
}

// What a yes for one more folder says, in the words of the machine for the others.
function termsOf({ place, allow }) {
  if (allow.any) return place.terms_any;
  if (!allow.folder) return place.terms;
  const all = [...place.folders.list, allow.folder];
  return place.terms.map((text, index) => (index === 1 ? `Agents can also start in ${all.join(', ')}, and in everything inside.` : text));
}

async function allowIt(sheet) {
  const { allow, machine, place } = sheet;
  let folders = null;
  if (allow.any) folders = { list: place.folders.list, any: true };
  else if (allow.folder) folders = { list: [...place.folders.list, allow.folder], any: place.folders.any };
  const body = { ask: 'allow', machine, allowed: true, folders, pin: allow.pin };
  if (allow.before) body.before = allow.before;
  if (allow.password) body.password = allow.password;
  // What was typed is gone from here, whatever comes back.
  Object.assign(allow, { pin: '', before: '', password: '' });
  const done = await askFor(sheet, body, () => draw());
  if (done) {
    addDone(`Agents can start on ${machine} now`);
    const wanted = allow.folder;
    await lookAt(sheet);
    if (wanted && sheet.place) chooseFolder(sheet, wanted);
    return;
  }
  const { code } = sheet.failure || {};
  if (['proof.paused', 'proof.password'].includes(code)) allow.asks = code.slice(6);
  wantFocus('start-pin');
  // Why it was refused takes room, so the field may be out of sight.
  setTimeout(() => document.getElementById('start-pin')?.scrollIntoView({ block: 'center' }), 60);
}

function allowParts(sheet, machine) {
  const { allow, place, isBusy } = sheet;
  const secret = (key, id, label, help) => checkedField(id, label, allow[key], (value) => { allow[key] = value; }, { type: 'password', help });
  const set = (any) => {
    allow.any = any;
    draw();
  };
  const isPaused = place.is_paused;
  let missing = null;
  if (isBusy) missing = `Asking ${machine.name}`;
  else if (!allow.pin) missing = 'Type the PIN first';
  else if (allow.asks === 'paused' && !allow.before && !allow.password) missing = 'Type the PIN from before, or the room password';
  else if (allow.asks === 'password' && !allow.password) missing = 'Type the room password';
  return [[
    h('div', { key: 'allow', class: 'lines' },
      h('h3', { class: 'heading' }, allow.folder ? 'Allow this folder?' : `Allow agents on ${machine.name}?`),
      note(isPaused ? 'You allowed it before, and the PIN changed since. So it needs your yes again.' : allow.folder ? `Agents on ${machine.name} cannot start in it yet. You can take your yes back in Machines.` : `${machine.name} does not start agents yet. One yes is enough, and you can take it back in Machines.`)),
    !allow.folder && segmented('Where they may start', [[false, null, 'Where agents worked'], [true, null, 'Any folder']], allow.any, set),
    h('ul', { key: 'terms', class: 'plain-list happens' }, termsOf(sheet).map((text) => h('li', { key: text, class: 'line top' }, icon('CHECK', 16), note(text)))),
    secret('pin', 'start-pin', 'PIN of this room', 'It goes with your yes, and is not kept.'),
    allow.asks === 'paused' && secret('before', 'start-before', 'PIN from before'),
    allow.asks && secret('password', 'start-password', allow.asks === 'paused' ? 'Or the room password' : 'Room password'),
    allow.folder && line(button('Back to the folders', () => {
      sheet.allow = null;
      draw();
    }, { look: 'bare' })),
  ], { label: 'Allow', run: () => allowIt(sheet), why: missing }];
}

// The folders in one, only at and below the home folder.
async function browse(sheet, folder, isAllowed = false) {
  const { machine } = sheet;
  const was = sheet.list;
  sheet.list = { ...(was || { path: '', folders: [], parent: null }), wanted: folder, isAllowed, isLoading: true };
  const list = await askFor(sheet, { ask: 'browse', machine, folder }, () => browse(sheet, folder, isAllowed));
  if (!sheet.list || sheet.list.wanted !== folder) return;
  if (list) Object.assign(sheet, { list: { ...list, wanted: folder, isAllowed, isLoading: false }, made: '' });
  else sheet.list.isLoading = false;
  draw();
}

function foldersView(sheet) {
  const { list, made } = sheet;
  const back = () => {
    Object.assign(sheet, { list: null, failure: null });
    wantFocus('start-browse');
  };
  const slash = list.path.includes('\\') ? '\\' : '/';
  const typed = made.trim();
  const isBad = /[\\/]/.test(typed) || typed.startsWith('.');
  const isThere = list.folders.some(({ name }) => name === typed);
  const path = typed ? `${list.path}${slash}${typed}` : list.path;
  const wrong = (isBad && 'This cannot be the name of a folder') || (isThere && 'This folder is there already');
  const use = () => (isAllowedIn(sheet, path) ? chooseFolder(sheet, path, Boolean(typed)) : (() => {
    sheet.list = null;
    beginAllow(sheet, typed ? list.path : path);
  })());
  sheet.submit = null;
  return [
    h('header', { class: 'line' }, iconButton('ARROW_LEFT', 'Back', back), grow(h('h2', { id: 'overlay-title', class: 'overlay-title' }, `Folders on ${sheet.machine}`))),
    h('div', { key: 'path', class: 'line' }, list.parent !== null && list.parent !== undefined && iconButton('ARROW_UP', 'One folder up', () => browse(sheet, list.parent)), grow(word(!list.path || list.path === sheet.place.home ? 'Home folder' : homely(sheet, list.path), 'medium'))),
    h('div', { key: `in ${list.path}`, class: 'scroll choices folders' },
      list.isLoading && h('p', { class: 'faint awaited' }, 'Reading the folder'),
      !list.isLoading && !list.folders.length && !sheet.failure && note('There is no folder in it.'),
      list.folders.map((folder) => row({ key: folder.path, height: null, bleed: true, leads: true }, () => browse(sheet, folder.path, folder.allowed), icon('FOLDER', 20), h('span', { class: 'lines grow' }, word(oneLine(folder.name, 80), 'medium')))),
      list.more && note('There are more than murmur shows.')),
    sheet.failure && h('div', { key: 'failure', role: 'alert', class: 'lines' }, failureLines(sheet.failure)),
    checkedField('start-made', 'Make a new folder in it', made, (value) => { sheet.made = value; }, { hint: 'Name', wrong: wrong ? { what: wrong } : null, maxlength: 100 }),
    h('div', { key: 'end', class: 'line ends' }, button('Cancel', back, { id: 'confirm-cancel' }),
      button(typed ? 'Make and use it' : 'Use this folder', use, { look: 'primary', blocked: blocked() || (list.isLoading && 'Reading the folder') || (!list.path && 'It is not known') || wrong || null })),
  ];
}

// As far as the page can know it. The machine checks it in any case.
function isAllowedIn({ place, list }, path) {
  const isIn = (folder) => path === folder || path.startsWith(`${folder}/`) || path.startsWith(`${folder}\\`);
  return place.folders.any || place.folders.list.some(isIn) || list.isAllowed || [...list.folders, ...place.recent].some(({ path: one, allowed }) => allowed && isIn(one));
}
