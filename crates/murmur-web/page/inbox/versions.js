// The cards about machines with different versions, and about new versions of murmur.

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

// As `Versions::about_lead`.
const isBefore09 = (version) => version === null || /^0\.[0-8]\./.test(version);
const aboutLead = ({ target, machines: all }) => !isBefore09(target) && all.some(({ version }) => isBefore09(version ?? null))
  && 'A machine from before 0.9 can show another lead until it is updated. The lead that the newer machines show is the right one.';

function versionsCard(versions, room) {
  const { target, machines: all } = versions;
  const lead = aboutLead(versions);
  return [versionList(all.map((machine) => versionMachine(machine, versions)), target, (choice, machine) => {
    if (choice === 'all') updateTo([], room);
    else if (choice === 'later') answerUpdate(target, 'later', room);
    else if (choice === 'one') updateTo([machine.name], room);
    else askOwner(machine, target);
  }), lead && note(lead)];
}

// murmur tells the other Human as well. A word from this one helps.
function askOwner({ name, human }, target) {
  const isCopied = copyText(`Please update murmur on ${name} to ${target}: press “Update all” in murmur there, or run \`murmur update\`. Until then our agents' messages wait.`, `Copied a message for ${human}. murmur on ${name} asks them too`);
  if (isCopied) versionsSeen.asked.add(`${name} ${target}`);
  draw();
}

const versionsPart = ({ what, room }) => h('div', { key: 'versions', class: 'section' }, versionsCard(what.versions, room));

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
      : h('div', { key: 'versions', class: 'section' }, row({ height: 44, bleed: true, leads: true }, () => {
        versionsSeen.isOpen = true;
        draw();
      }, icon('ARROWS_CLOCKWISE', 20, 'warn'), word(versionsTitle(quiet.what.versions), 'medium grow')))),
    fresh && h('div', { key: 'update', class: 'section' }, updateCard(fresh.what.notice, fresh.room)),
  ];
}

function updateCard({ release: { version, notes }, machines: names }, room) {
  const reason = blocked();
  return block({ key: 'update', class: 'ask-card', 'aria-label': 'New version' },
    cardTitle('DOWNLOAD_SIMPLE', 'accent', `murmur ${oneLine(version, 40)} is there`, `For ${names.join(', ')}. Your agents keep running`),
    clean(notes).trim() && messageSaid(`update ${version}`, clean(notes).trim()),
    h('div', { class: 'line wraps' }, button(names.length > 1 ? 'Install everywhere' : 'Install', () => updateTo([], room), { icon: 'DOWNLOAD_SIMPLE', look: 'primary', blocked: reason }),
      button('Later', () => answerUpdate(version, 'later', room, true), { blocked: reason, tip: 'murmur asks again tomorrow' }),
      button('Skip this version', () => answerUpdate(version, 'skip', room, true), { look: 'bare', blocked: reason, tip: 'murmur tells you about the one after it' })));
}
