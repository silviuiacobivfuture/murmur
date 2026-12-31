// The page of the shown room: an overview, its agents, tasks, people, what it is
// for, where new leads start, networks, storage, its name, and leaving it.

// Opens a dialog of /more.js.
const openRooms = (name, ...more) => withScript(lazy, (made) => openWithPin(made[name](...more)));

// Why the room itself cannot be changed from here.
const fixedRoom = () => guest() || blocked();
const setting = (name, about, control) => h('div', { key: `set ${name}`, class: 'line wraps' }, h('div', { class: 'lines grow' }, word(name, 'medium'), h('span', { class: 'small soft' }, about)), control);

function roomPage() {
  const { room } = state.status;
  const mark = markOf(shownIn(state.status));
  const message = button('Message all', () => openConversation(EVERYBODY), { icon: 'CHAT_TEXT', bareIcon: isPhone(), blocked: allAgents().length ? null : 'No agent is in the room yet' });
  return [
    h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'All rooms', goBack), grow(h('h1', { class: 'cut title' }, room), mark && word(mark, 'small guest')),
      message, actionMenu('room-menu', `More for ${room}`, [{ name: 'Save as a template', about: 'Its texts and roles, for another room.', icon: 'FILE', blocked: blocked(), run: () => openOverlay(saveTemplate()) }])),
    sections('room', room, [
      ['state', 'CROWN', 'Overview', statePart],
      ['agents', 'ROBOT', 'Agents', agentsPart],
      ['tasks', 'CHECKS', 'Tasks and projects', projectsPart],
      ['people', 'USERS_THREE', 'People and machines', peoplePart, peopleWords()],
      ['about', 'FILE', 'What it is for', textsPart, oneLine((roomNow().purpose || {}).text || '', 80) || 'Nothing written yet'],
      ['leads', 'DESKTOP', 'New leads', leadSettings, rolesNow().home ? `Start on ${rolesNow().home.machine}` : 'Not known yet'],
      ['nets', 'PLUGS', 'Networks', netSettings, netWords()],
      ['storage', 'FILES', 'Storage', storagePart, storageWords()],
      ['name', 'STACK', 'Name and leaving', namePart, `Its name is ${room}`],
    ]),
  ];
}

const LACKS = {
  lead: 'It needs a lead, which splits up the work and gives it out.',
  worker: 'It needs a worker, which does the tasks. The lead does not count as one.',
};
const addAgents = () => button('Add agents', () => openRooms('membersEdit'), { icon: 'ROBOT', blocked: blocked() });

const peopleWords = () => [state.status.humans.length > 1 && plural(state.status.humans.length, 'person', 'people'),
  onlineOf({ machines: machines().length, online: machines().filter(({ online }) => online).length }),
  state.status.phones.length > 0 && plural(state.status.phones.length, 'phone', 'phones')].filter(Boolean).join(' · ');
const netWords = () => (state.status.net ? `Only on ${state.status.net}` : 'On any network');
const storageWords = () => (state.storage ? `${size(state.storage.bytes + state.storage.received)} used on ${thisMachine()}` : 'Asking');

// One line: its name, how it is, and what changes it or leads to it.
const stateLine = (name, now, ...controls) => h('div', { key: `state ${name}`, class: 'line state-line' }, h('div', { class: 'line grow named' }, word(name, 'medium'), now), controls);
const leadsTo = (id, name) => button('Show', () => jumpTo('room', id), { 'aria-label': name });

// How the room is, before anything is opened.
function statePart() {
  const { lacks, tasks, projects } = roomNow();
  const { lead } = state.status;
  const mark = lead && agentAt(at(lead));
  const seen = mark && agentLook(mark.machine, mark.agent);
  const reason = whyNotManage();
  const count = machines().reduce((sum, { agents }) => sum + agents.length, 0);
  return [block({ key: 'state', class: 'state-lines' },
    stateLine('State', lacks.length ? badge('WARNING', 'Not ready', 'warn') : badge('CHECK_CIRCLE', 'Ready', 'good'), lacks.includes('worker') && chooseWorker()),
    lacks.length > 0 && Object.keys(LACKS).filter((what) => lacks.includes(what)).map((what) => note(LACKS[what])),
    lacks.length > 0 && note('Until then the lead gives out no tasks. You still can.'),
    stateLine('Lead', [lead ? agentName(at(lead), { kind: 'strong', full: true }) : faint('Nobody'), seen && badge(seen.icon, seen.word, seen.tone), mark && humanBadge(mark.machine)],
      lead ? chooseLead('Change', 'Change the lead') : chooseLead('Choose the lead', 'Choose the lead')),
    stateLine('Agents', word(count ? plural(count, 'agent', 'agents') : 'None yet'), addAgents()),
    stateLine('Machines', word(onlineOf({ machines: machines().length, online: machines().filter(({ online }) => online).length })), leadsTo('people', 'Show the people and machines')),
    pinLines(state.status.pin_set),
    passwordLines(reason),
    approvalLines(),
    stateLine('Tasks', word(!plane() ? 'Off, Plane is not connected' : (tasks ? `On, ${plural(projects.length, 'project', 'projects')}` : 'Off')), leadsTo('tasks', 'Show the tasks and projects')),
    stateLine('Network', word(netWords()), leadsTo('nets', 'Show the networks'))),
  whatIsThis()];
}

// The PIN: whether there is one, whether it is unlocked now, and what can be done.
function pinLines(isSet) {
  const edit = (purpose) => () => openOverlay(pinPrompt(purpose));
  let mark = badge('LOCK_OPEN', 'No PIN', 'warn');
  if (isSet) mark = isLocked() ? badge('LOCK', 'Set, locked', 'good') : badge('LOCK_OPEN', 'Set, unlocked now', 'accent');
  const isTheirs = guest();
  const change = (purpose, name, about, why = null) => [purpose, name, about, 'LOCK', blocked() || why];
  const changes = [change('change', 'Change the PIN', 'You type the PIN of now first.'), change('remove', 'Remove the PIN', 'You type it once more.'),
    change('forgot', 'Forgot the PIN', 'Your murmur password sets a new one.', isTheirs && 'Only the owner of a room knows its password')];
  return [
    stateLine('PIN', mark, isSet
      ? menuButton('pin-change', 'Change or remove the PIN', 'Change', changes, null, (purpose) => edit(purpose)(), null, true)
      : button('Set a PIN', edit('set'), { id: 'pin-set', icon: 'LOCK', look: 'primary', blocked: blocked() || (isTheirs && `Only on ${thisMachine()}: run \`murmur pin set\` there`) })),
    !isSet && note('Without a PIN, an agent that runs commands could allow its own messages or write as you.'),
    !isSet && isTheirs && note(`Only on ${thisMachine()}: run \`murmur pin set\` there. With the PIN, a lost phone could bring machines into this room in your name.`),
  ];
}
// The murmur password, on one line.
const passwordLines = (reason) => [
  stateLine('Password', badge('CHECK', 'Set', 'plain'), button('Change', () => openRooms('roomEdit', 'password'), { id: 'room-password', blocked: guest() || reason, 'aria-label': 'Change the password' })),
  !guest() && reason && reason !== blocked() && note(`${reason}.`),
];
// What the lines above mean, for whom asks.
const whatIsThis = () => block({ key: 'what' },
  line(button('What is this?', () => turnPart('room', 'what'), { id: 'room-what', 'aria-expanded': String(isOpenPart('room', 'what', '')) })),
  isOpenPart('room', 'what', '') && [note('A room is ready if it has a lead and at least one worker.'), PASSWORD_OR_PIN.map(note), state.status.pin_set && note(isHome() ? PIN_HOME : PIN_AWAY),
    note('Approvals are only for messages between your agents. More freedom needs your PIN, and you see first what would pass.')]);
// What each is for and when it is typed, in the words of the guide. Said only here.
const PASSWORD_OR_PIN = ['The PIN proves that you decide, and not a program. You type it when you decide something. If you forget the PIN, set a new one with the password.',
  'Your murmur password is the same for all your rooms and machines. You type it to log in, and once on each new machine.'];
const PIN_AWAY = 'With a PIN, this page asks for it once before you write messages or change anything in this room. It locks again 10 minutes after the last use.';
const PIN_HOME = 'This page asks for it once before you change who has access, storage limits or the main machine. The same is true before you start a Claude, let one run a command, or turn the page off. It locks again 10 minutes after the last use. Paired devices write messages and answer approvals without it.';

const storagePart = () => [storageSettings(), note(`This is about ${thisMachine()} only. Each machine keeps its own messages and files. To change another one, open murmur there.`)];

// A menu with the agents of this Human but one, or nothing if there are none.
function chooseAgent(id, text, name, except, choose, why) {
  const options = roomNow().agents.map(({ agent }) => at(agent)).filter((who) => who !== except).map((who) => [who, titleOf(who), who]);
  return options.length > 0 && menuButton(id, name, text, options, null, choose, why);
}
const chooseLead = (text, name) => chooseAgent('room-lead', text, name, state.status.lead && at(state.status.lead), (who) => act({ kind: 'lead', path: 'lead', agent: who, body: { agent: address(who) } }), guest());
const chooseWorker = () => chooseAgent('room-worker', 'Choose a worker', 'Choose a worker', state.status.lead && at(state.status.lead), (who) => setRoles(who, [...workOf(who).roles, 'worker']));

function agentsPart() {
  const { agents, projects } = roomNow();
  const all = agents.map(({ agent }) => at(agent)).sort((a, b) => isLead(b) - isLead(a));
  const known = [...projects].sort((a, b) => (a.key < b.key ? -1 : 1));
  const isKnown = (who) => known.some(({ key }) => key === workOf(who).project);
  const others = machines().filter((machine) => machine.is_foreign).flatMap((machine) => machine.agents.map(({ name }) => `${name}@${machine.name}`));
  const group = (title, list) => list.length > 0 && section(title, title, null, block({ class: 'rows' }, list.map(agentLine)));
  return [
    !agents.length && block({ key: 'none' }, note('No agent of yours is in this room yet.')),
    known.map(({ key, name }) => group(`${key} · ${oneLine(name, 60)}`, all.filter((who) => workOf(who).project === key))),
    group('Without a project', all.filter((who) => !isKnown(who))),
    group('Of others', others),
  ];
}

function agentLine(who) {
  const found = agentAt(who);
  const { roles } = workOf(who) || {};
  const seen = found ? agentLook(found.machine, found.agent) : { icon: 'WARNING', word: 'Not enabled now', tone: 'warn' };
  const task = taskOf(who);
  const doing = task ? `${task.key} ${oneLine(task.title, 80)}` : found && oneLine(found.agent.activity, 120);
  const about = [found ? lasting(seen.word, found.agent.since) : seen.word, doing].filter(Boolean).join(' · ');
  const whose = found && otherOf(found.machine);
  const where = [`${address(who).machine}${found && !found.machine.online ? ', offline' : ''}`, isLead(who) && 'Covers all projects', found && !whose && REACHES[reachOf(found.machine, found.agent)[0]]].filter(Boolean).join(' · ');
  return row({ key: who, height: null, bleed: true, leads: true, name: [`Open ${titleOf(who)}`, who, isLead(who) && 'lead', ...(roles || []), about, where].filter(Boolean).join(', '), 'data-item': '' }, () => openAbout(who),
    icon(seen.icon, 18, seen.tone),
    h('span', { class: 'lines grow' },
      h('span', { class: 'line wraps' }, agentName(who, { full: true, grow: true }), whose && word(`of ${whose}`, 'small guest'), isLead(who) && leadBadge(),
        roles && (roles.length ? roleChips(roles) : !isLead(who) && faint('No role yet'))),
      h('span', { class: 'small two-lines' }, about), h('span', { class: 'small soft two-lines' }, where)));
}

function peoplePart() {
  const { phones } = state.status;
  return [
    humanSettings(state.status),
    block({ key: 'machines' }, machines().map((machine) => [
      h('div', { key: machine.name, class: 'line wraps' }, icon(machine.is_this ? 'DESKTOP' : 'LAPTOP', 18),
        grow(word(machine.name, 'medium'), humanBadge(machine), faint(plural(machine.agents.length, 'agent', 'agents')), machine.facts && faint(`murmur ${oneLine(machine.facts.version, 40)}`)),
        badge(...(machine.online ? ['CHECK_CIRCLE', 'Online', 'good'] : ['WIFI_SLASH', 'Offline', 'plain']))),
      machine.is_this && rooms().length > 0 && note(inRooms())]),
    h('div', { key: 'phones', class: 'line' }, icon('DEVICE_MOBILE', 18), grow(word('Phones', 'medium'), faint(phones.join(', ') || 'None'))),
    line(button('Machines', () => openView('Machines'), { 'aria-label': 'Show the machines' })), machines().length === 1 && note(ALONE)),
    mainSettings(),
  ];
}

function namePart() {
  const { room } = state.status;
  const reason = whyNotManage();
  const others = rooms().filter(({ is_shown: shown }) => !shown).map(({ name }) => name);
  return [
    block({ key: 'name' }, valueRow('room-name', 'Name', room, {
      blocked: guest() || whyNotManage(), check: (text) => wrongName('room', text, { taken: others }), help: 'Everything in the room stays. Others join with the new name from then on.',
      save: (name) => act({ kind: 'rename', from: room, to: name, path: 'asks/arrange', body: { ask: 'rename_room', name } }),
    }), machines().some(({ facts }) => facts && /^0\.3\./.test(facts.version)) && note('Machines with murmur 0.3 show the old name until they are updated.')),
    block({ key: 'leave' }, note(`Takes ${thisMachine()} out of ${room}. You see what is lost before anything happens.`),
      line(button('Leave this room', () => openWithPin(leaving()), { id: 'room-leave', look: 'danger', blocked: reason }))),
    reason && reason !== blocked() && note(`${reason}.`),
    note(`Only ${thisMachine()} leaves here. To take out another machine, remove it under Machines.`),
  ];
}

function leaving() {
  const { room } = state.status;
  const isLast = machines().length === 1;
  const own = thisMachine();
  const count = (machines().find((machine) => machine.is_this) || { agents: [] }).agents.length;
  return askChange({
    title: `Leave ${room}?`, on: own, yes: 'Leave the room', isDanger: true, typed: isLast && room, typedName: 'the room',
    effects: {
      title: isLast ? 'No other machine is in it, so all of it is lost:' : `What is deleted on ${own}:`,
      lines: ['Messages, clips and files of this room', count > 0 && `${plural(count, 'agent leaves', 'agents leave')} it. ${count === 1 ? 'Its Claude keeps' : 'Their Claudes keep'} running`, !isLast && 'To come back, it has to join again'].filter(Boolean),
    },
    rest: !isLast && 'the other machines keep the room and what they have.',
    run: () => act({ kind: 'leave', name: room, path: 'leave', body: { name: room } }),
  });
}

Object.assign(CARD_TEXTS, {
  leave: [({ name }) => `${thisMachine()} did not leave ${name}`, ({ name }) => `${thisMachine()} left ${name}`],
});
