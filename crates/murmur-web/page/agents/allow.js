// The yes that a start needs first, for the machine or for one more folder, and the folders
// there. What it opens is said before the button, which allows it and starts.

const newYes = () => ({ any: false, password: '', asks: false });
const isClosed = (place) => !place.allowed || place.is_paused;
// It says its folders only to somebody who proved to be its Human.
const isShown = (place) => !isClosed(place) || Boolean(place.home);
const needsYes = ({ place, adds }) => isClosed(place) || Boolean(adds);

// What the yes says, in the words of the machine for all but the folder.
function termsOf({ place, adds, yes }) {
  if (yes.any) return place.terms_any;
  if (!adds) return place.terms;
  const all = [...place.folders.list, adds].join(', ');
  const where = isClosed(place) ? `Agents can start in ${all}, in everything inside, and where your agents worked before.` : `Agents can also start in ${all}, and in everything inside.`;
  return place.terms.map((text, index) => (index === 1 ? where : text));
}

async function allowIt(sheet) {
  const { yes, adds, machine, place } = sheet;
  const body = { ask: 'permit', machine, allowed: true, parts: ['starts'] };
  const { list: before, any: hadAny } = place.folders;
  if (adds || yes.any || hadAny || before.length) body.folders = { list: [...before, ...(adds ? [adds] : [])], any: hadAny || yes.any };
  if (yes.password) body.password = yes.password;
  // What was typed is gone from here, whatever comes back.
  yes.password = '';
  const done = await askFor(sheet, body, () => allowIt(sheet), 'asks/control');
  const wrong = done && done.parts.find(({ problem }) => problem);
  if (wrong) sheet.failure = wrong.problem;
  else if (done) {
    addDone(`Agents can start there on ${machine} now`);
    // Another machine or folder was chosen meanwhile, so nothing starts.
    if (sheet.place !== place || sheet.adds !== adds || !isOpenNow(sheet)) return;
    Object.assign(place, { allowed: true, is_paused: false, folders: body.folders || place.folders });
    const { any, list } = place.folders;
    for (const one of place.recent) one.allowed ||= any || list.includes(one.path);
    Object.assign(sheet, { adds: null, yes: newYes() });
    await startIt(sheet);
    return;
  }
  const { code } = sheet.failure || {};
  if (['proof.paused', 'proof.password', 'proof.wrong_password'].includes(code)) {
    yes.asks = true;
    wantFocus('start-password');
  }
  draw();
}

function yesPart(sheet, machine) {
  const { place, yes } = sheet;
  const set = (any) => {
    yes.any = any;
    draw();
  };
  const isNew = isClosed(place);
  const about = (place.is_paused && 'You allowed it before, and the PIN changed since.') || (isNew ? `${machine.name} does not start agents yet. One yes is enough.` : `Agents on ${machine.name} cannot start in it yet.`);
  return h('div', { key: 'yes', class: 'lines', role: 'group', 'aria-label': 'What you allow' }, h('h3', { class: 'heading' }, isNew ? `Allow starts on ${machine.name}?` : 'Allow this folder?'),
    note(`${about} You can take your yes back in Machines.`),
    segmented('Where they may start', [[false, null, sheet.adds ? 'Only this one' : 'Where they worked before'], [true, null, 'Any folder']], yes.any, set),
    h('ul', { key: 'terms', class: 'plain-list happens' }, termsOf(sheet).map((text) => h('li', { key: text, class: 'line top' }, icon('CHECK', 16), note(text)))),
    yes.asks && checkedField('start-password', 'Murmur password', yes.password, (value) => { yes.password = value; }, { type: 'password', help: 'It goes with your yes, and is not kept.' }));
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
  const given = (sheet.path || '').trim();
  const wrong = (isBad && 'This cannot be the name of a folder') || (isThere && 'This folder is there already');
  // One that is not there yet cannot be allowed, but the one around it can.
  const useGiven = () => {
    const full = inFull(sheet, given);
    sheet.path = '';
    chooseFolder(sheet, full, false, isAllowedIn(sheet, full) ? null : full);
  };
  const use = () => (given ? useGiven() : chooseFolder(sheet, path, Boolean(typed), isAllowedIn(sheet, path) ? null : list.path));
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
    checkedField('start-path', 'Or type the path of a folder', sheet.path || '', (value) => { sheet.path = value; }, { hint: '~/projects/shop', autocapitalize: 'off' }),
    h('div', { key: 'end', class: 'line ends' }, button('Cancel', back, { id: 'confirm-cancel' }),
      button(typed && !given ? 'Make and use it' : 'Use this folder', use, { look: 'primary', blocked: blocked() || (given ? !isPath(given) && UNCLEAR : (list.isLoading && 'Reading the folder') || (!list.path && 'It is not known') || wrong) || null })),
  ];
}

// With the home folder of the machine in place of `~`, as the machine lists its folders.
function inFull({ place: { home } }, path) {
  const full = home && path.startsWith('~') ? `${home}${path.slice(1)}` : path;
  const cut = full.replace(/[\\/]+$/, '');
  return !cut || cut.endsWith(':') ? full : cut;
}

// As far as the page can know it. The machine checks it in any case.
function isAllowedIn({ place, list }, path) {
  const isIn = (folder) => path === folder || path.startsWith(`${folder}/`) || path.startsWith(`${folder}\\`);
  return place.folders.any || place.folders.list.some(isIn) || list.isAllowed || [...list.folders, ...place.recent].some(({ path: one, allowed }) => allowed && isIn(one));
}
