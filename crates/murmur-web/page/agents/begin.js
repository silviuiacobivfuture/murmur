// Starts a new agent on any machine: where, in which folder and as what. What is not
// allowed yet is said below the folder, and one press allows it and starts. A machine of
// another Human gets a wish.
//
// The sheet keeps all that was typed until the agent is there, also after a refusal.

// A machine may have to be reached first, for which the computer waits a minute.
const START_PATIENCE = 80000;
const askStart = (body, path = 'asks/start') => call(path, body, START_PATIENCE);

const newAgent = (more = {}) => ({
  kind: 'new-agent', machine: null,
  // What there is on the machine, why that is not known, and whether it is asked for now.
  place: null, failure: null, isBusy: false,
  // For a new lead: { removes }, who leaves the room when it starts.
  leads: null,
  folder: null, create: false, name: '', isNamed: false, roles: [], project: null, tune: {}, window: true, choseWindow: false, isMore: false,
  // The wish that this answers, the list of folders, the folder that is not allowed yet, the
  // yes for it, and what began.
  wish: null, list: null, made: '', adds: null, yes: newYes(), begun: null, why: '', isAsked: false,
  view: newAgentView, ...more,
});
Object.assign(OVERLAY_WIDTHS, { 'new-agent': 500 });
OVERLAY_FOCUS['new-agent'] = () => 'start-machine';

function openNewAgent(more = {}) {
  const own = ownMachines();
  const first = own.find((machine) => machine.is_this && machine.online) || own.find(({ online }) => online) || own[0] || machines()[0];
  const sheet = newAgent({ machine: first && first.name, ...more });
  openOverlay(sheet);
  if (!isLocked()) lookAt(sheet);
}

const machineOf = (sheet) => machines().find(({ name }) => name === sheet.machine);

// Asks for the PIN, and goes on in the same sheet.
function unlockFor(sheet, then) {
  state.unlocked = false;
  openOverlay({ ...pinPrompt(state.status.pin_set ? 'unlock' : 'set'), under: sheet, then });
}

// Asks a machine for something this sheet needs. Gives null if it did not work.
async function askFor(sheet, body, then, path) {
  Object.assign(sheet, { failure: null, isBusy: true });
  draw();
  let reply = null;
  try {
    reply = await askStart(body, path);
  } catch (failure) {
    if (failure.code === LOCKED && isOpenNow(sheet)) unlockFor(sheet, then);
    else sheet.failure = failure;
  }
  sheet.isBusy = false;
  draw();
  return reply;
}

function isOpenNow(sheet) {
  let { overlay } = state;
  while (overlay && overlay !== sheet) overlay = overlay.under;
  return Boolean(overlay);
}

// What there is to choose on the machine.
async function lookAt(sheet) {
  const machine = machineOf(sheet);
  Object.assign(sheet, { place: null, list: null, yes: newYes(), failure: null });
  if (!machine || machine.is_foreign || !machine.online || !state.status.pin_set) {
    draw();
    return;
  }
  const { name } = machine;
  const place = await askFor(sheet, { ask: 'look', machine: name }, () => lookAt(sheet));
  // Another machine was chosen meanwhile.
  if (!place || sheet.machine !== name) return;
  Object.assign(sheet, { place, window: (sheet.choseWindow ? sheet.window : place.usual_window !== false) && !place.no_window });
  // For a lead, murmur's own folder is enough.
  if (isShown(place) && !sheet.folder && !sheet.leads) {
    const first = place.recent.find(({ allowed }) => allowed);
    if (first) chooseFolder(sheet, first.path);
  }
  draw();
}

function chooseMachine(sheet, name) {
  if (sheet.machine === name) return;
  Object.assign(sheet, { machine: name, folder: null, create: false, adds: null, window: true, choseWindow: false, isAsked: false });
  if (!sheet.isNamed) sheet.name = '';
  if (isLocked()) draw();
  else lookAt(sheet);
}

const takenOn = (sheet) => (machineOf(sheet) || { agents: [] }).agents.map(({ name }) => name);

// `adds` is the folder that has to be allowed for it, if one has.
function chooseFolder(sheet, path, create = false, adds = null) {
  Object.assign(sheet, { folder: path, create, adds, list: null, made: '' });
  const base = toLabel(baseName(path || 'agent'));
  // A name that somebody typed stays.
  if (!sheet.isNamed) sheet.name = checkName('agent', base, { taken: takenOn(sheet) }).free || base;
  draw();
}

async function startIt(sheet) {
  const { machine, folder, create, name, roles, project, tune, window: hasWindow, wish } = sheet;
  const agent = { folder, create, name: name.trim(), roles, project, model: tune.model || null, effort: tune.effort || null, window: hasWindow };
  if (sheet.leads) Object.assign(agent, { name: null, roles: [], project: null, lead: true });
  const body = wish ? { ask: 'answer', machine, id: wish.id, agent } : { ask: 'new', machine, agent };
  const reply = await askFor(sheet, body, () => startIt(sheet));
  if (!reply) return;
  Object.assign(sheet, { begun: { id: reply.id, machine, at: now(), again: () => startIt(sheet) }, wish: null });
  // Only now there is a new one, so the old one may go.
  const old = sheet.leads && sheet.leads.removes;
  if (old) {
    sheet.leads = {};
    withScript(machinesScript, ({ leaves }) => act(leaves(old)));
  }
  load();
}

async function askOwner(sheet) {
  const { machine, name, why } = sheet;
  const reply = await askFor(sheet, { ask: 'wish', machine, from: 'user', name: name.trim() || null, why: why.trim() }, () => askOwner(sheet));
  if (reply) sheet.isAsked = reply.id || true;
  draw();
}

function newAgentView(sheet) {
  if (!state.status) return null;
  const machine = machineOf(sheet);
  if (!machine) return null;
  if (sheet.begun) return startingView(sheet);
  if (sheet.list) return foldersView(sheet);
  const [body, main] = sheetParts(sheet, machine);
  sheet.submit = main && !main.why ? main.run : null;
  return [
    overlayTitle(sheet.wish ? `An agent for ${oneLine(sheet.wish.wish.by, 60)}` : sheet.leads ? 'New lead' : 'New agent'),
    h('div', { key: 'form', class: 'scroll start-form' },
      setting('Machine', aboutMachine(machine), menuButton('start-machine', `Machine: ${machine.name}`, machine.name,
        machines().map((one) => [one.name, one.name, aboutMachine(one), machineIcon(one.name)]), machine.name, (name) => chooseMachine(sheet, name), sheet.wish ? 'They asked for this machine' : null)),
      body),
    sheet.failure && h('div', { key: 'failure', role: 'alert', class: 'lines' }, failureLines(sheet.failure),
      sheet.failure.code === 'start.folder' && sheet.folder && !sheet.adds && !sheet.create && line(button('Allow this folder', () => {
        sheet.failure = null;
        chooseFolder(sheet, sheet.folder, sheet.create, sheet.folder);
      }, { icon: 'CHECK' }))),
    h('div', { key: 'end', class: 'line ends' }, button(sheet.isAsked ? 'Close' : 'Cancel', closeOverlay, { id: 'confirm-cancel' }),
      main && button(main.label, main.run, { id: 'start-main', look: 'primary', blocked: blocked() || main.why })),
  ];
}

function aboutMachine(machine) {
  if (machine.is_foreign) return `It belongs to ${otherOf(machine)}. You can ask for an agent.`;
  if (!machine.online) return 'It is off or cannot be reached.';
  return machine.is_this ? 'This page comes from it.' : 'Yours.';
}

// What stands below the machine, and the main button for it.
function sheetParts(sheet, machine) {
  if (machine.is_foreign) return wishParts(sheet, machine);
  const other = ownMachines().find((one) => one.name !== machine.name && !startLack(one));
  if (!machine.online) {
    return [stateNote('WIFI_SLASH', `${machine.name} cannot be reached`, other ? 'Choose another machine, or turn it on. murmur then sees it by itself.' : 'Turn it on. murmur then sees it by itself.'),
      other ? { label: `Use ${other.name}`, run: () => chooseMachine(sheet, other.name) } : { label: 'Look again', run: () => load() }];
  }
  if (!state.status.pin_set) {
    return [stateNote('LOCK', 'This needs a PIN', 'An agent has your rights on that computer. So each start needs the PIN of the room, and this room has none.'),
      { label: 'Set a PIN', run: () => unlockFor(sheet, () => lookAt(sheet)), why: guest() }];
  }
  if (isLocked()) {
    return [[note(`murmur starts Claude in a folder on ${machine.name}. It joins this room as an agent.`), note('It has your rights on that computer, and uses your Claude account.')],
      { label: 'Unlock', run: () => unlockFor(sheet, () => lookAt(sheet)) }];
  }
  const { place } = sheet;
  if (!place) {
    return sheet.isBusy ? [stateNote('HOURGLASS', `Looking at ${machine.name}`, 'This usually takes a moment.'), null] : [null, { label: 'Try again', run: () => lookAt(sheet) }];
  }
  // Without a proof that counts there, it does not say which folders it has.
  if (isClosed(place) && !isShown(place)) {
    const { name } = machine;
    return [place.is_paused
      ? stateNote('HAND_PALM', `${name} waits for your yes again`, 'You allowed it before, and the PIN changed since.')
      : stateNote('HAND_PALM', `${name} does not start agents yet`, 'One yes is enough. murmur shows first what it opens.'),
    { label: 'Allow it', run: () => openPermit(name, 'starts', () => lookAt(sheet)) }];
  }
  if (place.missing) return [h('div', { key: 'missing', class: 'lines' }, failureLines(place.missing)), { label: 'Try again', run: () => lookAt(sheet) }];
  const asks = needsYes(sheet);
  return [formParts(sheet, machine), {
    label: sheet.isBusy ? 'Starting' : asks ? 'Allow and start' : sheet.leads ? 'Start the lead' : 'Start agent', run: () => (asks ? allowIt(sheet) : startIt(sheet)), why: whyNotStart(sheet),
  }];
}

const stateNote = (glyph, title, about) => h('div', { key: title, class: 'line top state-note' }, icon(glyph, 20), h('div', { class: 'lines grow' }, h('p', { class: 'medium' }, title), note(about)));

const nameProblem = (sheet) => wrongName('agent', sheet.name, { taken: takenOn(sheet) });

function whyNotStart(sheet) {
  if (sheet.isBusy) return 'It is starting';
  const wrong = !sheet.leads && nameProblem(sheet);
  return wrong ? wrong.what : needsYes(sheet) && sheet.yes.asks && !sheet.yes.password ? 'Type your murmur password' : null;
}

function formParts(sheet, machine) {
  const { place } = sheet;
  return [
    windowPart(sheet, machine),
    folderPart(sheet, place),
    // murmur gives a lead its name and role.
    !sheet.leads && checkedField('start-name', 'Name', sheet.name, (value) => Object.assign(sheet, { name: value, isNamed: true }), {
      wrong: nameProblem(sheet), help: `Others write to ${sheet.name.trim() || 'it'}@${machine.name}.`, maxlength: MAX_NAME,
    }),
    moreFold(sheet),
    h('ul', { key: 'happens', class: 'plain-list happens', 'aria-label': 'What happens then' }, whatHappens(sheet, machine).map((text) => h('li', { key: text, class: 'line top' }, icon('CHECK', 16), note(text)))),
    needsYes(sheet) && yesPart(sheet, machine),
    !sheet.wish && !sheet.leads && line(button('Add a Claude that is open', () => addClaude(machine.name), { small: true, blocked: blocked() })),
  ];
}

function folderPart(sheet, place) {
  const known = place.recent.slice(0, 3);
  const isOther = sheet.folder && !known.some(({ path }) => path === sheet.folder);
  const all = isOther ? [{ path: sheet.folder, name: baseName(sheet.folder), allowed: !sheet.adds, trusted: true }, ...known.slice(0, 2)] : known;
  return h('div', { key: 'folder', class: 'lines', role: 'radiogroup', 'aria-label': 'Folder' }, word('Folder', 'medium'),
    all.map((folder) => folderRow(sheet, folder, sheet.create && folder.path === sheet.folder)),
    folderRow(sheet, { path: null, name: 'No project', allowed: true, trusted: true }, false),
    line(button('Choose another folder', () => browse(sheet, null), { icon: 'FOLDER', id: 'start-browse' })));
}

function folderRow(sheet, { path, name, allowed, trusted }, isNew) {
  const isOn = sheet.folder === path;
  const about = path === null ? "murmur's own folder. Enough for questions." : homely(sheet, path);
  const more = (isNew && 'murmur makes it') || (!allowed && 'Not allowed yet') || (!trusted && 'Claude asks there if you trust it');
  return row({ key: `folder ${path}`, height: null, bleed: true, role: 'radio', 'aria-checked': String(isOn), class: `row bleed folder ${isOn ? 'is-on' : ''}` },
    () => chooseFolder(sheet, path, false, allowed ? null : path),
    icon(isOn ? 'CHECK_CIRCLE' : 'FOLDER', 20, isOn ? 'accent' : 'plain'),
    h('span', { class: 'lines grow' }, word(oneLine(name, 80), 'medium'), h('span', { class: 'small soft cut' }, oneLine(about, 200)), more && h('span', { class: `small ${allowed ? 'soft' : 'warn'}` }, more)));
}

// The home folder is long and says nothing.
function homely({ place }, path) {
  const { home } = place;
  return home && (path === home || path.startsWith(`${home}/`) || path.startsWith(`${home}\\`)) ? `~${path.slice(home.length)}` : path;
}

// Both ways are seen at once, with what each means.
function windowPart(sheet, machine) {
  const { no_window: none, background } = sheet.place;
  const ways = [
    [true, 'DESKTOP', 'In a window', none ? sentence(none.message) : `You can watch it and type to it on ${machine.name}.`, !none],
    [false, 'ROBOT', 'In the background', background ? 'You see it only in murmur. You can open its window later.' : `${machine.name} cannot run an agent without a window.`, background],
  ];
  return h('div', { key: 'window', class: 'lines', role: 'radiogroup', 'aria-label': 'How it runs' }, word('How it runs', 'medium'),
    ways.map(([hasWindow, glyph, title, about, can]) => choiceRow({
      key: title, id: hasWindow ? 'start-window' : 'start-background', isOn: sheet.window === hasWindow, can, glyph, title, about,
    }, () => {
      Object.assign(sheet, { window: hasWindow, choseWindow: true });
      draw();
    })));
}

function moreFold(sheet) {
  const { roles, project, tune, isMore } = sheet;
  const chosen = [roles.join(', '), project && project.key, oneLine(tune.model || '', 40), tune.effort].filter(Boolean).join(' · ');
  // Those that Plane has, and until they came those of the room.
  const projects = (sheet.projects || roomNow().projects).map(({ id, key, name, review = null }) => [key, key, oneLine(name, 80), { id, key, review }]);
  return h('div', { key: 'more', class: 'lines' },
    row({ key: 'more-fold', id: 'start-more', height: null, bleed: true, class: 'row bleed start-fold', 'aria-expanded': String(isMore) }, () => {
      sheet.isMore = !isMore;
      if (sheet.isMore && !sheet.projects && plane()) projectsFor(sheet);
      draw();
      if (sheet.isMore) setTimeout(() => document.getElementById('start-more')?.scrollIntoView({ block: 'start' }), 60);
    }, icon('CARET_RIGHT', 16), h('span', { class: 'lines grow' }, word(sheet.leads ? 'Model and effort' : 'Roles, project, model and effort', 'medium'), h('span', { class: 'small soft cut' }, chosen || 'You can also choose them later'))),
    isMore && h('div', { key: 'more-body', class: 'start-more' },
      !sheet.leads && setting('Roles', 'What it does with tasks.', roleChoice('start-role', 'the new agent', ['worker', 'reviewer'], roles, (role, isOn) => {
        sheet.roles = isOn ? [...roles, role] : roles.filter((one) => one !== role);
        draw();
      })),
      !sheet.leads && projects.length > 0 && setting('Project', 'It gets tasks from it.', menuButton('start-project', 'Project of the new agent', project ? project.key : 'No project', [[null, 'No project', 'It then gets no tasks.'], ...projects.map((one) => one.slice(0, 3))], project && project.key, (key) => {
        sheet.project = key && projects.find(([one]) => one === key)[3];
        draw();
      })),
      latePart(driveScript, 'tuneFields', 'start', tune, (next) => {
        sheet.tune = next;
        draw();
      }, 'What this room has set for new agents.')));
}

async function projectsFor(sheet) {
  try {
    sheet.projects = (await call('asks/plane', { ask: 'projects' })).projects.filter(({ writes }) => writes);
    draw();
  } catch {
    // Those of the room stay.
  }
}

// Said before the button that does it.
function whatHappens(sheet, machine) {
  const where = sheet.folder ? homely(sheet, sheet.folder) : "a folder of murmur's own";
  const { recent } = sheet.place;
  const known = recent.find(({ path }) => path === sheet.folder);
  return [
    `Claude starts ${sheet.window ? 'in a window' : 'in the background'} on ${machine.name}, in ${oneLine(where, 120)}.`,
    sheet.folder && (sheet.create || !known || !known.trusted) && 'If Claude asks in its window whether you trust the folder, answer there.',
    sheet.leads && 'It leads this room from then on. It gets a summary of what was going on.',
    sheet.leads && sheet.leads.removes && `${sheet.leads.removes} leaves the room when this start begins.`,
    'It has your rights there, and uses your Claude account.',
  ].filter(Boolean);
}

function wishParts(sheet, machine) {
  const owner = otherOf(machine);
  if (sheet.isAsked) {
    const said = askedFor(machine).find(({ id, answer }) => id === sheet.isAsked && answer);
    if (said) {
      const [glyph, , title, help] = answerWords(said.answer, owner);
      return [stateNote(glyph, title, help), null];
    }
    return [stateNote('CHECK_CIRCLE', `Asked ${owner}`, `The agent starts only if they say yes, and then appears on ${machine.name}. The question stays there for 24 hours.`), null];
  }
  const wrong = sheet.name.trim() ? nameProblem(sheet) : null;
  return [[
    note(`Only ${owner} can start an agent on ${machine.name}. murmur shows them your question.`),
    h('label', { key: 'why', class: 'checked' }, h('span', { class: 'medium' }, 'What is it for?'), h('span', { class: 'well field long-field' }, h('textarea', {
      id: 'start-why', rows: 3, value: sheet.why, maxlength: 500, oninput: (event) => {
        sheet.why = event.target.value;
        draw();
      },
    }))),
    checkedField('start-name', 'Name', sheet.name, (value) => Object.assign(sheet, { name: value, isNamed: true }), { wrong, help: 'You can leave it empty.', maxlength: MAX_NAME }),
  ], { label: `Ask ${owner}`, run: () => askOwner(sheet), why: (sheet.isBusy && 'It is being sent') || (!sheet.why.trim() && 'Say first what it is for') || (wrong && wrong.what) }];
}
