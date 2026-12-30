// Machines with different versions, and new versions of murmur.

const versionsNow = () => state.status && state.status.versions;
// Whether the Human still has to say what to do about them.
const isOpenVersions = ({ later, running }) => !later && !running;
const versionName = (version) => ({ '?': 'version not known yet' }[version] || version || '0.1.1 or older');

// Those of other Humans that were asked here, and whether a list was put away.
const versionsSeen = { asked: new Set(), isOpen: false };

function versionMachine({ machine: name, version, is_newest: isNewest, online, since, waiting, human, update }, { target, running }) {
  let how = null;
  if (update === 'running') how = { is: 'running', said: `${name} loads and checks ${target}. Its agents keep running` };
  else if (update && update.failed) how = { is: 'failed', failure: update.failed };
  else if (human && versionsSeen.asked.has(`${name} ${target}`)) how = { is: 'asked' };
  else if (running && !isNewest && !online && !human) how = { is: 'later' };
  return {
    name, isThis: name === thisMachine(), human, version: isNewest ? target : versionName(version), update: isNewest ? null : how,
    away: online ? null : (since ? span(since) : 'some time'), waits: waiting ? `${plural(waiting, 'thing waits', 'things wait')}` : null,
  };
}

const answerUpdate = (version, answer, room, isNew = false) => act({ kind: 'update-answer', path: 'asks/updates', room, version, answer, isNew, body: { ask: 'answer', version, answer } });
const updateTo = (list, room) => act({ kind: 'update', path: 'update', room, machine: list[0] || null, body: { machines: list } });

function versionsCard(versions, room) {
  const { target, machines: all } = versions;
  return versionList(all.map((machine) => versionMachine(machine, versions)), target, (choice, machine) => {
    if (choice === 'all') updateTo([], room);
    else if (choice === 'later') answerUpdate(target, 'later', room);
    else if (choice === 'one') updateTo([machine.name], room);
    else askOwner(machine, target);
  });
}

// murmur tells the other Human as well. A word from this one helps.
function askOwner({ name, human }, target) {
  copyText(`Please update murmur on ${name} to ${target}: press “Update all” in murmur there, or run \`murmur update\`. Until then our agents' messages wait.`, `Copied a message for ${human}. murmur on ${name} asks them too`);
  versionsSeen.asked.add(`${name} ${target}`);
  draw();
}

const versionsTitle = ({ target, machines: all }) => {
  const behind = all.filter((machine) => !machine.is_newest).map((machine) => machine.machine);
  return `Different versions: ${behind.length > 2 ? `${behind.length} machines need` : `${behind.join(' and ')} ${behind.length > 1 ? 'need' : 'needs'}`} ${target}`;
};

const versionsPart = ({ what, room }) => h('div', { key: 'versions', class: 'home-part' }, versionsCard(what.versions, room));

// Where the card was from which the updates were started.
function runningPart() {
  const entry = waitingItems().find(({ what }) => what.kind === 'versions' && what.versions.running);
  return entry && versionsPart(entry);
}

// What waits for nobody: versions that were put off, and a new version that can be
// installed.
function updatesPart() {
  const entries = waitingItems().filter(({ what }) => ['versions', 'update'].includes(what.kind));
  const quiet = entries.find(({ what }) => what.kind === 'versions' && what.versions.later && !what.versions.running);
  const fresh = entries.find(({ what }) => what.kind === 'update');
  return [
    quiet && (versionsSeen.isOpen
      ? versionsPart(quiet)
      : h('div', { key: 'versions', class: 'home-part' }, h('button', { type: 'button', class: 'notice versions notice-row', onclick: () => {
        versionsSeen.isOpen = true;
        draw();
      } }, icon('ARROWS_CLOCKWISE', 18, 'update'), word(versionsTitle(quiet.what.versions), 'medium grow'), faint('Show')))),
    fresh && h('div', { key: 'update', class: 'home-part' }, updateCard(fresh.what.notice, fresh.room)),
  ];
}

function updateCard({ release: { version, notes }, machines: names }, room) {
  const reason = blocked();
  return card({ key: 'update', class: 'ask-card', 'aria-label': 'New version' },
    cardTitle('DOWNLOAD_SIMPLE', 'accent', `murmur ${oneLine(version, 40)} is there`, `For ${names.join(', ')}. Your agents keep running`),
    clean(notes).trim() && messageSaid(`update ${version}`, clean(notes).trim()),
    h('div', { class: 'line wraps' }, button(names.length > 1 ? 'Install everywhere' : 'Install', () => updateTo([], room), { icon: 'DOWNLOAD_SIMPLE', look: 'primary', blocked: reason }),
      button('Later', () => answerUpdate(version, 'later', room, true), { blocked: reason, tip: 'murmur asks again tomorrow' }),
      button('Skip this version', () => answerUpdate(version, 'skip', room, true), { look: 'bare', blocked: reason, tip: 'murmur tells you about the one after it' })));
}

// Whether this machine looks for new versions by itself.
const lookSettings = () => card({ key: 'look' },
  h('div', { class: 'line wraps' }, word('Look for new versions', 'medium'), segmented('Look for new versions', [[true, 'CHECK', 'On'], [false, 'PROHIBIT', 'Off']], !state.status.update_check_off, (enabled) => {
    if (enabled === Boolean(state.status.update_check_off) && isOnline()) act({ kind: 'update-look', path: 'asks/updates', enabled, body: { ask: 'look', enabled } });
  }), h('span', { class: 'grow' }), button('Look now', () => act({ kind: 'update-check', path: 'asks/updates', body: { ask: 'check' } }), { icon: 'ARROWS_CLOCKWISE', blocked: blocked() })),
  note(`Once a day, ${thisMachine()} asks GitHub which version is the newest. That says nothing about you. Nothing is installed before you say so.`));

// What keeps a message at a machine with another version, or null.
function versionWait(to) {
  const versions = versionsNow();
  if (!versions) return null;
  const { machine } = address(to);
  const late = versions.machines.filter(({ machine: name, is_newest: isNewest }) => !isNewest && (name === machine || name === thisMachine()));
  const isBetween = machine !== thisMachine() && late.length && versions.machines.find(({ machine: name }) => name === machine);
  // Both could be behind, and with the same version.
  const own = versions.machines.find(({ machine: name }) => name === thisMachine());
  return isBetween && own && own.version !== isBetween.version ? `until ${(late.find(({ machine: name }) => name === machine) || late[0]).machine} has ${versions.target}` : null;
}

const planeSettings = () => {
  const now = plane();
  const place = now && `${now.address}/${now.workspace}`;
  return card({ key: 'plane' }, h('div', { class: 'line wraps' }, grow(now
    ? badge(...(now.problem ? ['WARNING_CIRCLE', 'Connected, with a problem', 'bad'] : ['CHECK_CIRCLE', 'Connected', 'good'])) : badge('CIRCLE_DASHED', 'Off', 'plain'), now && faint(place)),
  now && button('Tasks', () => openView('Tasks'), { icon: 'CHECK_SQUARE' }), button(now ? 'Plane' : 'Connect Plane', () => openView('Plane'))),
  note(now ? 'Whether agents get tasks is set for each room, and the project for each agent.' : 'Off until you connect it. The tasks are kept in Plane, a program for projects that you or your company runs. murmur shows you each step.'));
};
