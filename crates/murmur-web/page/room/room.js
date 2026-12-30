// The page of the shown room: whether it is ready, its agents, what it is for,
// approvals, tasks, people, password and PIN, networks, storage, and leaving it.

// Opens a dialog of /more.js.
const openRooms = (name, ...more) => withScript(lazy, (made) => openWithPin(made[name](...more)));

// Why the room itself cannot be changed from here.
const fixedRoom = () => guest() || blocked();
const setting = (name, about, control) => h('div', { key: `set ${name}`, class: 'line wraps' }, h('div', { class: 'lines grow' }, word(name, 'medium'), h('span', { class: 'small soft' }, about)), control);

function roomPage() {
  const { room } = state.status;
  const mark = markOf(shownIn(state.status));
  const message = button('Message all', () => openConversation(EVERYBODY), { icon: 'CHAT_TEXT', look: 'primary', bareIcon: isPhone(), blocked: allAgents().length ? null : 'No agent is in the room yet' });
  return [
    h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'All rooms', goBack), grow(h('h1', { class: 'cut title' }, room), mark && word(mark, 'small guest')),
      message, actionMenu('room-menu', `More for ${room}`, [{ name: 'Save as a template', about: 'Its texts and roles, for another room.', icon: 'FILE', blocked: blocked(), run: () => openOverlay(saveTemplate()) }])),
    sections('room', room, [
      ['ready', 'CROWN', 'Ready to work', readyPart],
      ['agents', 'ROBOT', 'Agents', agentsPart],
      ['about', 'FILE', 'What it is for', textsPart],
      ['approvals', 'HAND_PALM', 'Approvals', approvalsPart],
      ['tasks', 'CHECKS', 'Tasks and projects', projectsPart],
      ['people', 'USERS_THREE', 'People and machines', peoplePart],
      ['safety', 'LOCK', 'Password and PIN', safetyPart],
      ['nets', 'PLUGS', 'Networks', netSettings],
      ['storage', 'FILES', 'Storage', storageSettings],
      ['name', 'STACK', 'Name and leaving', namePart],
    ]),
  ];
}

const LACKS = {
  lead: 'It needs a lead, which splits up the work and gives it out.',
  worker: 'It needs a worker, which does the tasks. The lead does not count as one.',
};
const addAgents = () => button('Add agents', () => openRooms('membersEdit'), { icon: 'ROBOT', blocked: blocked() });

function readyPart() {
  const { lacks } = roomNow();
  const { lead } = state.status;
  const mark = lead && agentAt(at(lead));
  const seen = mark && agentLook(mark.machine, mark.agent);
  return [
    card({ key: 'ready' },
      line(lacks.length ? badge('WARNING', 'Not ready', 'warn') : badge('CHECK_CIRCLE', 'Ready', 'good')),
      lacks.length ? Object.keys(LACKS).filter((what) => lacks.includes(what)).map((what) => note(LACKS[what])) : note('It has a lead and at least one worker.'),
      lacks.length > 0 && [note('Until then the lead gives out no tasks. You still can.'),
        h('div', { key: 'choose', class: 'line wraps' }, lacks.includes('lead') && chooseLead('Choose the lead', 'Choose the lead'), lacks.includes('worker') && chooseWorker(), addAgents())],
      divider(),
      h('div', { key: 'lead', class: 'line wraps' }, grow(word('Lead', 'medium'), lead ? agentName(at(lead), { kind: 'strong', full: true }) : faint('Nobody'),
        seen && badge(seen.icon, seen.word, seen.tone), mark && humanBadge(mark.machine)), lead && chooseLead('Change', 'Change the lead'))),
    leadSettings(),
  ];
}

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
  const group = (title, list) => list.length > 0 && homePart(title, title, null, card({ class: 'home-rows' }, list.map(agentLine)));
  return [
    !agents.length && card({ key: 'none' }, note('No agent of yours is in this room yet.')),
    known.map(({ key, name }) => group(`${key} · ${oneLine(name, 60)}`, all.filter((who) => workOf(who).project === key))),
    group('Without a project', all.filter((who) => !isKnown(who))),
    group('Of others', others),
    line(addAgents()),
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
  return row({ key: who, height: null, bleed: true, name: [`Open ${titleOf(who)}`, who, isLead(who) && 'lead', ...(roles || []), about, where].filter(Boolean).join(', '), 'data-item': '' }, () => openAbout(who),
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
    card({ key: 'machines' }, machines().map((machine) => [
      h('div', { key: machine.name, class: 'line wraps' }, icon(machine.is_this ? 'DESKTOP' : 'LAPTOP', 18),
        grow(word(machine.name, 'medium'), humanBadge(machine), faint(plural(machine.agents.length, 'agent', 'agents')), machine.facts && faint(`murmur ${oneLine(machine.facts.version, 40)}`)),
        badge(...(machine.online ? ['CHECK_CIRCLE', 'Online', 'good'] : ['WIFI_SLASH', 'Offline', 'plain']))),
      machine.is_this && rooms().length > 0 && note(inRooms())]),
    h('div', { key: 'phones', class: 'line' }, icon('DEVICE_MOBILE', 18), grow(word('Phones', 'medium'), faint(phones.join(', ') || 'None'))),
    line(button('Machines and phones', () => openView('Settings'), { icon: 'GEAR' })), machines().length === 1 && note(ALONE)),
    mainSettings(),
  ];
}

const safetyPart = () => [
  card({ key: 'password' }, h('div', { class: 'line wraps' }, grow(word('Password', 'medium'), faint('Lets a machine join as yours')),
    button('Change', () => openRooms('roomEdit', 'password'), { id: 'room-password', blocked: guest() || whyNotManage(), 'aria-label': 'Change the password' }))),
  pinSettings(state.status.pin_set),
  card({ key: 'defaults' }, setting('Defaults for new rooms', defaultsWords(), button('Settings', () => openView('Settings'), { icon: 'GEAR', 'aria-label': 'Open the settings' }))),
];

function namePart() {
  const { room } = state.status;
  const others = rooms().filter(({ is_shown: shown }) => !shown).map(({ name }) => name);
  return [
    card({ key: 'name' }, valueRow('room-name', 'Name', room, {
      blocked: guest() || whyNotManage(), check: (text) => wrongName('room', text, { taken: others }), help: 'Everything in the room stays. Others join with the new name from then on.',
      save: (name) => act({ kind: 'rename', from: room, to: name, path: 'asks/arrange', body: { ask: 'rename_room', name } }),
    }), machines().some(({ facts }) => facts && /^0\.3\./.test(facts.version)) && note('Machines with murmur 0.3 show the old name until they are updated.')),
    card({ key: 'leave' }, note(`Takes ${thisMachine()} out of ${room}. You see what is lost before anything happens.`),
      line(button('Leave this room', () => openWithPin(leaving()), { id: 'room-leave', look: 'danger', blocked: whyNotManage() }))),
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
