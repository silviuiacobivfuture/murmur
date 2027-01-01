// Plane, where tasks are kept: connecting it step by step, and what is
// connected. It is loaded once somebody opens it.

const PLANE_STEPS = ['Give murmur an account of its own', 'Where is your Plane?', 'Make the account', 'Make a key', 'Look at what was found'];
// The key is only here, and only until it was used or this page is left.
// `on` is the machine that gets the key, if it is not the one of this page.
const newSetup = () => ({ on: null, step: 0, typed: '', key: '', found: null, failure: null, busy: '', you: null, isSure: false, again: false, wants: null, projects: null });
const setup = { ...newSetup(), turn: 0 };

function leavePlane() {
  // Where the Human was stays, without what is secret or was found with it.
  Object.assign(setup, { key: '', found: null, failure: null, on: null, isSure: false, again: false, wants: null, projects: null, step: Math.min(setup.step, 3) });
}

// A key for a machine. With a Plane that is connected already, only the key is left to do.
function giveKey(machine) {
  const now = plane();
  openView('Plane');
  Object.assign(setup, newSetup(), { turn: here.turn, on: machine.is_this ? null : machine.name, again: Boolean(now), typed: now ? planePage(now.address, now.workspace) : '', step: now ? 3 : 0 });
  wantFocus(now ? 'plane-key' : 'plane-step-0');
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

// Which machines get the key.
function keyMachines() {
  if (setup.on) return [setup.on];
  const { main, order } = rolesNow();
  return [...new Set([main ? main.machine : thisMachine(), ...order])];
}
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
    reply = (setup.on ? (await call('asks/control', { ask: 'do', machine: setup.on, change: { request: 'plane', ...body } }, 80000)).answer : await call('asks/plane', body, 60000)) || {};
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
    const { key, you, isSure, on } = setup;
    const done = await askPlane('connect', { ask: 'connect', address: to, workspace, key, you, own_account: isSure });
    if (!done) return;
    Object.assign(setup, newSetup());
    addDone(on ? `${on} has the key of Plane` : 'Plane is connected');
    if (on && state.view === 'Plane') goBack();
    await load();
  },
  async projects() {
    const found = await askPlane('projects', { ask: 'projects' });
    if (found) setup.projects = found.projects;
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
  const isGuide = !plane() || setup.again || Boolean(setup.on);
  return [
    h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'Back', () => (setup.again && !setup.on ? leavePlane() || draw() : goBack()), { tip: 'Back (Esc)' }),
      grow(h('h1', { class: 'cut title' }, setup.on ? `Key of Plane on ${setup.on}` : isGuide ? 'Connect Plane' : 'Plane'))),
    column('plane', WIDEST, isGuide ? guidePart() : connectedPart()),
  ];
}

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
    setup.on && note(`The key goes to ${setup.on} through the encrypted connection between your machines. This machine does not keep it.`),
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
    const lacks = (isOwnKey(found) && !isSure && 'Say above that you want this account') || (!found.projects.some(({ writes }) => writes) && 'The key opens no project where agents could work');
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
    type: 'password', help: `It is kept encrypted on ${inWords(keyMachines())}, and nowhere else. If the key has to go to another machine, murmur asks you first. murmur never shows it again, and no agent gets it.`,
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
    isOwnKey(found) && h('section', { key: 'own', class: 'notice warn', 'aria-label': 'Whose account' },
      h('div', { class: 'line top' }, icon('WARNING', 18, 'warn'), h('div', { class: 'lines grow' }, h('h4', { class: 'strong' }, isYours ? 'This is your own account' : 'This account manages the whole workspace'),
        note(isYours ? 'What your agents do in Plane will look as if you did it, and the key opens all that you can.' : 'Whoever has the key can change everything there. An account with the role Member is enough.'))),
      h('label', { class: 'offer' }, h('input', { id: 'plane-sure', type: 'checkbox', checked: isSure, onchange: (event) => {
        setup.isSure = event.target.checked;
        draw();
      } }), h('span', null, 'I know that, and want to use it'))),
    others.map((failure) => h('section', { key: failure.message, class: 'line top' }, icon('WARNING', 16, 'warn'), h('div', { class: 'lines' }, h('p', { class: 'medium' }, sentence(failure.message)), note(sentence(failure.why)), note(`What to do: ${failure.fix}.`)))),
    h('div', { key: 'projects', class: 'lines' }, h('h4', { class: 'medium' }, `It opens ${plural(projects.length, 'project', 'projects')}`), projectLines(projects)),
    pick.length > 0 && h('div', { key: 'you', class: 'lines' }, h('div', { class: 'line wraps' }, h('span', { class: 'medium' }, 'Who are you there?'),
      menuButton('plane-you', `Who are you there: ${you ? you.name : 'Choose'}`, you ? you.name : 'Choose', [...pick, ['', 'None of them', 'Every task there then waits for your yes']], you && you.id, (id) => {
        setup.you = people.find((one) => one.id === id) || null;
        draw();
      })), note('Tasks that you write in Plane then start without asking you. Those of others wait for your yes.')),
    whatIsSent(),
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
  const { address: to, workspace, account, you, asker, keepers, at: seen, unsent, problem } = plane();
  const { projects, busy, failure } = setup;
  const used = roomNow().projects;
  const reason = blocked() || guest();
  const facts = [
    ['Address', `${to}/${workspace}`], ['Account', account.name], ['You', you ? you.name : 'Not chosen. Every task from Plane waits for your yes'],
    ['The key is on', inWords(keepers) || 'no machine. Type it again'],
    ['Last answer', seen ? `${when(seen)}${asker ? `, to ${asker}` : ''}` : 'None yet'],
    unsent > 0 && ['Not sent yet', plural(unsent, 'change', 'changes')],
  ].filter(Boolean);
  const wide = projects && projects.filter(({ connected }) => !connected);
  return [
    problem && h('section', { key: 'problem', class: 'notice bad', role: 'alert' }, h('h2', { class: 'strong' }, 'Plane does not answer'), failureLines(problem)),
    block({ key: 'facts' }, h('div', { class: 'line' }, grow(problem ? badge('WARNING_CIRCLE', 'Connected, with a problem', 'bad') : badge('CHECK_CIRCLE', 'Connected', 'good')), outside('Open Plane', planePage(to, workspace))),
      h('dl', { class: 'facts' }, facts.map(([name, text]) => h('div', { key: name, class: 'value' }, h('dt', { class: 'value-name soft' }, name), h('dd', { class: 'grow text' }, text))))),
    section('projects', 'Projects of your agents', null, block({},
      used.map(({ id, key, name, open }) => h('p', { key: id, class: 'line wraps' }, word(key, 'strong'), word(oneLine(name, 60)), faint(`${open} open`))),
      !used.length && note('No agent has a project yet. Choose one for an agent, and turn tasks on in the room. The agent then gets tasks from it, and from no other.'),
      h('div', { class: 'line' }, button(used.length ? 'Change it in the room' : 'Choose a project for an agent', () => openPart('agents'), { look: used.length ? '' : 'primary' })))),
    section('key', 'The key', null, block({},
      projects ? [h('p', { class: 'medium' }, wide.length ? 'It also opens projects that no agent uses' : 'It opens only what your agents use'), projectLines(projects),
        wide.length > 0 && note('Your agents cannot reach these through murmur. But somebody who has the key can reach them. So take the account out of them in Plane.')]
        : note('Check from time to time if it opens more than your agents need.'),
      failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
      h('div', { class: 'line wraps' }, button(busy ? 'Looking' : 'Look what it opens', DOES.projects, { blocked: reason || (busy && 'It is on its way') || null }),
        button('Use another key', () => {
          Object.assign(setup, { again: true, typed: `${planePage(to, workspace)}` });
          goStep(3);
        }, { blocked: reason }),
        button('Disconnect', () => openOverlay(disconnectSheet()), { look: 'danger', blocked: reason })))),
    whatIsSent(),
  ];
}

function disconnectSheet() {
  const { address: to, keepers, unsent } = plane();
  return askChange({
    title: 'Disconnect Plane?', on: thisMachine(), isDanger: true, yes: 'Disconnect',
    effects: { title: 'From then on:', lines: [
      `The key is deleted on ${inWords(keepers) || 'every machine'}.`, 'Your agents get no more tasks, and this list is empty.',
      ...(unsent ? [`${plural(unsent, 'change', 'changes')} that Plane does not have yet ${unsent === 1 ? 'is' : 'are'} lost.`] : []),
    ] },
    rest: `all tasks stay in Plane, as they are. Agents keep their projects. Delete the key in Plane too: ${planePage(to, KEY_PAGE)}`,
    run: () => act({ kind: 'plane-off', path: 'asks/plane', body: { ask: 'disconnect' } }),
  });
}

planeScript.made = { view: planeView, leave: leavePlane, giveKey };
