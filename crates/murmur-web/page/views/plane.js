// Plane, where tasks are kept: connecting it step by step, the accounts that are
// connected, and what this room uses of them. It is loaded once somebody opens it.

const PLANE_STEPS = ['Give murmur an account of its own', 'Where is your Plane?', 'Make the account', 'Make a key', 'Look at what was found'];
// The key is only here, and only until it was used or this page is left.
// `of` is the account that gets a new key. `picked`: projects that are being chosen.
const newSetup = () => ({ of: null, step: 0, typed: '', key: '', name: '', isSwitch: false, found: null, failure: null, busy: '', you: null, isSure: false, again: false, wants: null, projects: null, picked: null, accounts: null, seen: null });
const setup = { ...newSetup(), turn: 0 };

function leavePlane() {
  // Where the Human was stays, without what is secret or was found with it.
  Object.assign(setup, newSetup(), { typed: setup.typed, step: setup.of ? 0 : Math.min(setup.step, 3) });
}

// The steps for one more account, or for a new key of one: then only the key is left to do.
function guideFor(one) {
  const { accounts, seen } = setup;
  Object.assign(setup, newSetup(), { accounts, seen, again: true, of: one && one.id ? one : null, typed: one ? planePage(one.address, one.workspace) : '' });
  goStep(one ? 3 : 0);
  draw();
}

// The first words of a path that are no workspace.
const NO_WORKSPACE = ['settings', 'profile', 'login', 'sign-in', 'sign-up', 'accounts', 'god-mode', 'api', 'create-workspace', 'invitations', 'onboarding', 'workspace-invitations'];

// The address of Plane and the workspace, from that of any of its pages.
function readPlane(typed) {
  const text = typed.trim();
  const example = 'Copy it from the browser while your Plane is open, such as https://plane.example.com/shop/projects';
  if (!text) return { wrong: { what: 'The address is missing', why: example } };
  let url;
  try {
    url = new URL(/^\w+:\/\//.test(text) ? text : `https://${text}`);
  } catch {
    url = null;
  }
  if (!url || !/^https?:$/.test(url.protocol) || url.username) return { wrong: { what: 'This is not the address of a page', why: example } };
  const [workspace] = url.pathname.split('/').filter(Boolean);
  if (!workspace || NO_WORKSPACE.includes(workspace)) {
    return { wrong: { what: 'The name of your workspace is missing', why: `It is the first word after the address, such as shop in ${url.origin}/shop. Open your projects in Plane, and copy the address then.` } };
  }
  return { address: url.origin, workspace };
}

// The cloud has another address for programs than for people.
const KEY_PAGE = 'settings/profile/api-tokens';

const inWords = (names) => names.join(', ').replace(/, ([^,]*)$/, ' and $1');

function goStep(step) {
  Object.assign(setup, { step, failure: null });
  if (step < 4) Object.assign(setup, { found: null, isSure: false });
  wantFocus({ 1: 'plane-address', 3: 'plane-key' }[step] || `plane-step-${step}`);
}

// Asks as `act` does, but keeps the key nowhere else. With a PIN, it goes on
// once that was given.
async function askPlane(what, body) {
  if (blocked() || setup.busy) return null;
  if (isLocked()) {
    setup.wants = what;
    openOverlay(pinPrompt('unlock'));
    return null;
  }
  Object.assign(setup, { busy: what, failure: null, wants: null });
  draw();
  const { turn } = here;
  let reply = null;
  try {
    reply = (await call('asks/plane', body, 60000)) || {};
  } catch (failure) {
    if (failure.code === LOCKED) state.unlocked = false;
    if (turn === here.turn) Object.assign(setup, { failure });
  }
  if (turn !== here.turn) return null;
  setup.busy = '';
  draw();
  return reply;
}

const DOES = {
  async check() {
    const { address: to, workspace } = readPlane(setup.typed);
    const found = await askPlane('check', { ask: 'check', address: to, workspace, key: setup.key });
    if (found && state.view === 'Plane') {
      Object.assign(setup, { found, you: found.people.length === 1 ? found.people[0] : null, step: 4 });
      wantFocus('plane-step-4');
    }
  },
  async connect() {
    const { address: to, workspace } = readPlane(setup.typed);
    const { key, you, isSure, of, name, isSwitch } = setup;
    const isMore = !of && hasAccount() && !isSwitch;
    // A new key is for the same account, which the Human saw when they connected it.
    const more = of ? { own_account: true, account: of.id } : { you, own_account: isSure, name: name.trim() || null, switch: isSwitch };
    const done = await askPlane('connect', { ask: 'connect', address: to, workspace, key, ...more });
    if (!done) return;
    Object.assign(setup, newSetup());
    addDone(of ? `${of.name} has the new key, on all your machines` : isMore ? 'The account is connected' : 'Plane is connected');
    await load();
  },
  async projects() {
    const found = await askPlane('projects', { ask: 'projects' });
    if (found) Object.assign(setup, { projects: found.projects, picked: setup.picked && pickedNow() });
    draw();
  },
};

function planeView() {
  if (setup.turn !== here.turn) Object.assign(setup, newSetup(), { turn: here.turn });
  // The PIN was given, or it was not.
  if (setup.wants && !state.overlay) {
    const { wants } = setup;
    setup.wants = null;
    if (!isLocked()) DOES[wants]();
  }
  const now = plane();
  const seen = JSON.stringify([here.turn, now && [now.connection, now.keepers, now.problem && now.problem.code]]);
  if (setup.seen !== seen && !guest() && isOnline()) loadAccounts(seen);
  const isGuide = Boolean(guest()) || setup.again || (!now && Boolean(setup.accounts) && !setup.accounts.length);
  const title = !isGuide ? 'Plane' : setup.of ? `A new key for ${setup.of.name}` : hasAccount() ? 'Connect another account' : 'Connect Plane';
  return [
    h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'Back', () => (setup.again ? leavePlane() || draw() : goBack()), { tip: 'Back (Esc)' }), grow(h('h1', { class: 'cut title' }, title))),
    column('plane', WIDEST, isGuide ? guidePart() : [now ? connectedPart() : unusedPart(), accountsPart(), whatIsSent()]),
  ];
}

// The room has one, and its key is here.
const hasAccount = () => Boolean(plane() && plane().connection);

const listOf = (sign, lines) => h('ul', { class: 'signs' }, lines.map((text) => h('li', { 'data-sign': sign }, text)));

function guidePart() {
  const closed = guest();
  if (closed) return note(`${closed}. Only they can connect it to Plane.`);
  const { step, busy, failure } = setup;
  const made = [whyOwn, whereItIs, makeAccount, makeKey, whatWasFound];
  const { address: to, workspace } = readPlane(setup.typed);
  const said = [null, to && `${to}/${workspace}`, null, null];
  return [
    note('Plane is a program for projects that you or your company runs, or its paid cloud. Your agents get their tasks from it, and you see them here and in Plane. The setup takes about ten minutes.'),
    steps('Connect Plane', PLANE_STEPS.map((title, index) => {
      const isNow = index === step;
      const body = isNow && [made[index](), failure && h('div', { key: 'failure', class: 'notice bad', role: 'alert' }, failureLines(failure)), stepButtons(index, busy)];
      return {
        title, body, said: index < step && said[index],
        is: index < step ? 'done' : (isNow ? (failure ? 'failed' : 'now') : 'later'),
      };
    })),
  ];
}

function stepButtons(index, busy) {
  const { typed, key, found, isSure } = setup;
  const wrong = index === 1 && readPlane(typed).wrong;
  const waits = busy ? 'It is on its way' : blocked();
  const back = index > 0 && button('Back', () => goStep(index - 1), { blocked: busy ? waits : null });
  let next = button('Go on', () => goStep(index + 1), { id: `plane-step-${index}`, look: 'primary', blocked: wrong ? wrong.what : null });
  if (index === 3) next = button(busy ? 'Looking' : 'Look what it opens', DOES.check, { id: 'plane-step-3', look: 'primary', blocked: waits || (key.trim() ? null : 'Paste the key first') });
  if (index === 4) {
    const lacks = (isOwnKey(found) && !setup.of && !isSure && 'Say above that you want this account') || (nameWrong() && 'Correct the name') || (!found.projects.some(({ writes }) => writes) && 'The key opens no project where agents could work');
    next = button(busy ? 'Connecting' : 'Connect', DOES.connect, { id: 'plane-step-4', look: 'primary', blocked: waits || lacks || null });
  }
  return h('div', { key: 'next', class: 'line' }, next, back);
}

const isOwnKey = (found) => Boolean(found) && (found.is_own_account || found.is_admin);

const whyOwn = () => h('div', { class: 'two-ways' },
  h('section', { class: 'block' }, h('div', { class: 'line wraps' }, h('h4', { class: 'strong' }, 'An account only for murmur'), badge('CHECK', 'Better', 'good')),
    listOf('+', ['In Plane you see what your agents did, and what you did.', 'Its key opens only the projects that you choose.']),
    listOf('–', ['You make it once. It counts as one more user of your Plane.'])),
  h('section', { class: 'block' }, h('h4', { class: 'strong' }, 'Your own account'),
    listOf('+', ['Nothing to set up.']),
    listOf('–', ['What agents do looks as if you did it.', 'Whoever has the key can do all that you can, in every project.'])));

const whereItIs = () => {
  const { wrong } = readPlane(setup.typed);
  return checkedField('plane-address', 'The address of any page of it', setup.typed, (value) => { setup.typed = value; }, {
    wrong: setup.typed.trim() ? wrong : null, hint: 'https://plane.example.com/shop', help: 'Open your projects in Plane, and copy the address from the browser.', inputmode: 'url',
    onkeydown: (event) => { if (event.key === 'Enter' && !wrong) goStep(2); },
  });
};

const stepTask = (title, text, ...more) => h('li', { key: title }, h('div', { class: 'lines' }, h('p', { class: 'medium' }, title), note(text), more.length > 0 && h('div', { class: 'line wraps' }, more)));

function makeAccount() {
  const { address: to, workspace } = readPlane(setup.typed);
  return h('ol', { class: 'do-list' },
    stepTask('Invite it to Plane', 'Press “Add member”. Give an e-mail address that is not your own, and the role Member.', outside('Open the members', planePage(to, `${workspace}/settings/members`))),
    stepTask('Do you sign in with Gitea, GitHub, Google or a company login?', 'Then murmur needs a user there first, with that e-mail address. Sign in to Plane with it once, best in a private window.'),
    stepTask('Add it to the projects for your agents', 'Open the project and choose “Members”. Add the account as Member. Leave it out of all other projects.', outside('Open the projects', planePage(to, `${workspace}/settings/projects`))));
}

function makeKey() {
  const { address: to } = readPlane(setup.typed);
  const page = planePage(to, KEY_PAGE);
  return [h('ol', { class: 'do-list' },
    stepTask('Sign in to Plane as murmur’s account', 'Use a private window, because you are signed in as yourself here. Then open this page there.', outside('Open the keys', page), button('Copy its address', () => copyText(page, 'Copied the address'), { icon: 'COPY' })),
    stepTask('Press “Add personal access token”', 'Call it murmur, without an end date. Plane shows the key only once: copy it.')),
  checkedField('plane-key', 'Paste the key here', setup.key, (value) => { setup.key = value; }, {
    type: 'password', help: 'It is kept encrypted on all your machines, and goes to each one that you add later. It never goes to a machine of somebody else. murmur never shows it again, and no agent gets it.',
    onkeydown: (event) => { if (event.key === 'Enter' && setup.key.trim()) DOES.check(); },
  })];
}

const SENT = 'A task’s title, text and state, the names of your agents without their machines, and what they say about the result.';
const NOT_SENT = 'Messages, questions and what agents do, files, and the names of your machines, folders and rooms.';

function whatWasFound() {
  const { found, isSure, you } = setup;
  const { account, version, projects, people, findings, is_own_account: isYours } = found;
  const others = findings.filter(({ code }) => code !== 'plane.own_account');
  const pick = people.map(({ id, name }) => [id, name, '']);
  return [
    h('p', { key: 'account', class: 'line wraps' }, icon('CHECK_CIRCLE', 16, 'good'), h('span', null, 'The key is that of ', h('strong', null, oneLine(account.name, 60))), faint(version && `Plane ${version}`)),
    isOwnKey(found) && !setup.of && h('section', { key: 'own', class: 'notice warn', 'aria-label': 'Whose account' },
      h('div', { class: 'line top' }, icon('WARNING', 18, 'warn'), h('div', { class: 'lines grow' }, h('h4', { class: 'strong' }, isYours ? 'This is your own account' : 'This account manages the whole workspace'),
        note(isYours ? 'What your agents do in Plane will look as if you did it, and the key opens all that you can.' : 'Whoever has the key can change everything there. An account with the role Member is enough.'))),
      h('label', { class: 'offer' }, h('input', { id: 'plane-sure', type: 'checkbox', checked: isSure, onchange: (event) => {
        setup.isSure = event.target.checked;
        draw();
      } }), h('span', null, 'I know that, and want to use it'))),
    others.map((failure) => h('section', { key: failure.message, class: 'line top' }, icon('WARNING', 16, 'warn'), h('div', { class: 'lines' }, h('p', { class: 'medium' }, sentence(failure.message)), note(sentence(failure.why)), note(`What to do: ${failure.fix}.`)))),
    h('div', { key: 'projects', class: 'lines' }, h('h4', { class: 'medium' }, `It opens ${plural(projects.length, 'project', 'projects')}`), projectLines(projects)),
    !setup.of && nameAndUse(),
    !setup.of && pick.length > 0 && h('div', { key: 'you', class: 'lines' }, h('div', { class: 'line wraps' }, h('span', { class: 'medium' }, 'Who are you there?'),
      menuButton('plane-you', `Who are you there: ${you ? you.name : 'Choose'}`, you ? you.name : 'Choose', [...pick, ['', 'None of them', 'Every task there then waits for your yes']], you && you.id, (id) => {
        setup.you = people.find((one) => one.id === id) || null;
        draw();
      })), note('Tasks that you write in Plane then start without asking you. Those of others wait for your yes.')),
    whatIsSent(),
  ];
}

const nameWrong = () => Boolean(setup.name.trim()) && !isLabel(setup.name.trim());
const ofLabel = { what: 'Use small letters, digits and “-”', why: 'Such as shop or my-company.' };

function nameAndUse() {
  const { workspace } = readPlane(setup.typed);
  return [
    checkedField('plane-name', 'What do you call this account?', setup.name, (value) => { setup.name = value; }, { wrong: nameWrong() ? ofLabel : null, hint: workspace, help: 'Only you see the name. Without one, murmur uses the workspace.' }),
    hasAccount() && h('label', { key: 'switch', class: 'offer' }, h('input', { id: 'plane-switch', type: 'checkbox', checked: setup.isSwitch, onchange: (event) => {
      setup.isSwitch = event.target.checked;
      draw();
    } }), h('span', null, 'Use it in this room now. The tasks of the room are then those of this account')),
  ];
}

const sentence = (text) => `${text.charAt(0).toUpperCase()}${text.slice(1).replace(/\.$/, '')}.`;
const whatIsSent = () => h('section', { key: 'sent', class: 'well sent' },
  h('p', null, h('span', { class: 'medium' }, 'Goes to Plane: '), SENT), h('p', null, h('span', { class: 'medium' }, 'Never goes there: '), NOT_SENT),
  note('Plane is not part of murmur. Everybody in a project can read its tasks, and so can whoever runs the server. murmur does not encrypt them.'));

const projectLines = (projects) => h('ul', { class: 'plain-list' }, projects.map(({ id, key, name, writes, connected }) => h('li', { key: id, class: 'line wraps' },
  icon(writes ? 'CHECK' : 'PROHIBIT', 16, writes ? 'good' : 'plain'), word(oneLine(name, 60), 'medium'), faint(key),
  !writes && faint('only to read, agents cannot work there'), connected && faint(`used by ${inWords(inGroup(groupOfKey(key)).map((who) => nameIn(who))) || 'another room'}`))));

function connectedPart() {
  const { address: to, workspace, account, you, asker, keepers, at: seen, unsent, problem, connection } = plane();
  const facts = [
    connection && ['Called', connection[1]],
    ['Address', `${to}/${workspace}`], account.name && ['Account', account.name], ['You', you ? you.name : 'Not chosen. Every task from Plane waits for your yes'],
    ['The key is on', inWords(keepers) || 'no machine that was on yet'],
    ['Last answer', seen ? `${when(seen)}${asker ? `, to ${asker}` : ''}` : 'None yet'],
    unsent > 0 && ['Not sent yet', plural(unsent, 'change', 'changes')],
  ].filter(Boolean);
  return [
    problem && h('section', { key: 'problem', class: 'notice bad', role: 'alert' }, h('h2', { class: 'strong' }, problemTitle(problem)), failureLines(problem),
      !connection && h('div', { class: 'line wraps' }, button('Type the key here', () => guideFor({ address: to, workspace }), { look: 'primary', blocked: blocked() }),
        button('Use no account here', () => openOverlay(useSheet(null)), { blocked: blocked() }))),
    block({ key: 'facts' }, h('div', { class: 'line' }, grow(problem ? badge('WARNING_CIRCLE', 'Connected, with a problem', 'bad') : badge('CHECK_CIRCLE', 'Connected', 'good')), outside('Open Plane', planePage(to, workspace))),
      h('dl', { class: 'facts' }, facts.map(([name, text]) => h('div', { key: name, class: 'value' }, h('dt', { class: 'value-name soft' }, name), h('dd', { class: 'grow text' }, text))))),
    connection && projectsHere(),
  ];
}

const problemTitle = ({ code }) => ({ 'plane.key_lost': 'You need a new key', 'plane.key_away': 'The key is not here yet', 'plane.no_key': 'The key is not here yet' }[code] || 'Plane does not answer');

// Accounts are connected, and this room uses none.
const unusedPart = () => block({ key: 'unused' }, badge('CIRCLE_DASHED', 'This room uses no account', 'plain'),
  note(setup.accounts ? 'So its agents get no tasks. Choose one of your accounts below, or connect another one.' : 'Looking which accounts you have.'));

const pickedNow = () => roomNow().projects.map(({ id }) => id);
const isUsed = ({ key }) => inGroup(groupOfKey(key)).length > 0;

// As `plane_lacks` in murmur-proto.
const PLANE_PARTS = { module: 'Module', estimate: 'Estimate' };
const planeLacks = (off = [], missing = []) => [
  off.length > 0 && `Turned off in Plane, so murmur leaves it out: ${off.map((one) => PLANE_PARTS[one] || oneLine(one, 40)).join(', ')}.`,
  missing.length > 0 && `Plane has no state for: ${missing.map((one) => (TASK_STATES[one] || ['', oneLine(one, 40)])[1]).join(', ')}. No task can go there.`,
].filter(Boolean);

function projectsHere() {
  const { projects, picked, busy, failure } = setup;
  const used = roomNow().projects;
  const reason = blocked() || guest();
  const look = (isPicking) => {
    setup.picked = isPicking ? pickedNow() : null;
    DOES.projects();
  };
  const wide = projects && projects.some(({ id }) => !used.some((one) => one.id === id));
  return section('projects', 'Projects of this room', null, block({},
    !picked && used.map(({ id, key, name, open, off, missing }) => h('div', { key: id, class: 'lines' }, h('p', { class: 'line wraps' }, word(key, 'strong'), word(oneLine(name, 60)), faint(`${open} open`), !isUsed({ key }) && faint('no agent yet')), planeLacks(off, missing).map((lack) => note(lack)))),
    !picked && !used.length && note('There is none yet. Choose them here, then give one to an agent, and turn tasks on in the room.'),
    picked && projects && pickList(projects, picked),
    !picked && projects && [h('p', { key: 'opens', class: 'medium' }, wide ? 'The key also opens projects that this room does not use' : 'The key opens only what this room uses'), projectLines(projects),
      wide && note('Your agents cannot reach these through murmur. But somebody who has the key can reach them. So take the account out of those that no room of yours uses.')],
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    picked && projects ? h('div', { key: 'pick', class: 'line wraps' }, button('Save', savePicked, { look: 'primary', blocked: reason }), button('Cancel', () => {
      setup.picked = null;
      draw();
    })) : h('div', { key: 'do', class: 'line wraps' }, button(busy ? 'Looking' : 'Choose the projects', () => look(true), { look: used.length ? '' : 'primary', blocked: reason || (busy && 'It is on its way') || null }),
      button('Give one to an agent', () => openPart('agents')), button('Look what the key opens', () => look(false), { blocked: reason || (busy && 'It is on its way') || null }))));
}

const pickList = (projects, picked) => h('div', { key: 'list', role: 'group', 'aria-label': 'Projects of this room' }, projects.map((one) => h('label', { key: one.id, class: 'offer' },
  h('input', { type: 'checkbox', checked: picked.includes(one.id) || isUsed(one), disabled: !one.writes || isUsed(one), onchange: (event) => {
    setup.picked = event.target.checked ? [...picked, one.id] : picked.filter((id) => id !== one.id);
    draw();
  } }), h('span', null, `${one.key} · ${oneLine(one.name, 60)}`, (!one.writes || isUsed(one)) && faint(one.writes ? ' an agent works in it' : ' only to read, agents cannot work there')))));

function savePicked() {
  const { projects, picked } = setup;
  const chosen = projects.filter((one) => one.writes && (picked.includes(one.id) || isUsed(one)));
  Object.assign(setup, { picked: null, projects: null });
  propose({ change: 'projects', projects: chosen.map(({ id, key, review }) => ({ id, key, review: review || null })) }, {
    refuse: (failure) => {
      Object.assign(setup, { failure });
      draw();
    },
  });
}

planeScript.made = { view: planeView, leave: leavePlane };
