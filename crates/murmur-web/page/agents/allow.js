// The yes for one more folder on a machine, and the folders there.

function beginAllow(sheet, folder) {
  sheet.allow = { folder, any: false, password: '', asks: false };
  sheet.failure = null;
  draw();
}

// What a yes for one more folder says, in the words of the machine for the others.
function termsOf({ place, allow }) {
  if (allow.any) return place.terms_any;
  const all = [...place.folders.list, allow.folder];
  return place.terms.map((text, index) => (index === 1 ? `Agents can also start in ${all.join(', ')}, and in everything inside.` : text));
}

async function allowIt(sheet) {
  const { allow, machine, place } = sheet;
  const folders = { list: [...place.folders.list, allow.folder], any: place.folders.any || allow.any };
  const body = { ask: 'permit', machine, allowed: true, parts: ['starts'], folders };
  if (allow.password) body.password = allow.password;
  // What was typed is gone from here, whatever comes back.
  allow.password = '';
  const done = await askFor(sheet, body, () => allowIt(sheet), 'asks/control');
  const wrong = done && done.parts.find(({ problem }) => problem);
  if (wrong) sheet.failure = wrong.problem;
  else if (done) {
    addDone(`Agents can start there on ${machine} now`);
    await lookAt(sheet);
    if (sheet.place) chooseFolder(sheet, allow.folder);
    return;
  }
  const { code } = sheet.failure || {};
  if (['proof.paused', 'proof.password'].includes(code)) {
    allow.asks = true;
    wantFocus('start-password');
  }
  draw();
}

function allowParts(sheet, machine) {
  const { allow, isBusy } = sheet;
  const set = (any) => {
    allow.any = any;
    draw();
  };
  const missing = (isBusy && `Asking ${machine.name}`) || (allow.asks && !allow.password && 'Type your murmur password') || null;
  return [[
    h('div', { key: 'allow', class: 'lines' }, h('h3', { class: 'heading' }, 'Allow this folder?'),
      note(`Agents on ${machine.name} cannot start in it yet. You can take your yes back in Machines.`)),
    segmented('Where they may start', [[false, null, 'Only this one'], [true, null, 'Any folder']], allow.any, set),
    h('ul', { key: 'terms', class: 'plain-list happens' }, termsOf(sheet).map((text) => h('li', { key: text, class: 'line top' }, icon('CHECK', 16), note(text)))),
    allow.asks && checkedField('start-password', 'Murmur password', allow.password, (value) => { allow.password = value; }, { type: 'password', help: 'It goes with your yes, and is not kept.' }),
    line(button('Back to the folders', () => {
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
