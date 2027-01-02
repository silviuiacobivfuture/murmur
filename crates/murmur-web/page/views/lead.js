// What to do when the lead is away, and where a new one may start.

const mayStart = (machine) => Boolean(roleFacts(machine) && roleFacts(machine).start_allowed);

// Why nothing can be started on a machine, or null.
function cannotStart(machine) {
  if (!machine.online) return `${machine.name} is offline.`;
  if (!roleFacts(machine)) return `${machine.name} needs a newer murmur.`;
  return mayStart(machine) ? null : `${machine.name} does not allow it yet.${` Allow it once in ${machine.is_this ? 'the room, under “The lead”' : `Machines, on the page of ${machine.name}, under “Start agents”`}.`}`;
}

const isLeaderless = () => rolesNow().leading.state === 'away';

function leadCard({ leading }, room) {
  const { state: how, agent, since } = leading;
  if (how === 'starting') {
    return block({ key: 'lead', class: 'ask-card' },
      cardTitle('HOURGLASS', 'accent', `A new lead is starting on ${leading.machine}`, 'This takes up to 90 seconds'),
      note('It first reads what the old one was working on, and then leads your agents. You need not do anything.'));
  }
  if (how !== 'away' && how !== 'waiting') return null;
  const waits = how === 'waiting';
  return block({ key: 'lead', class: 'ask-card' },
    cardTitle('CROWN', waits ? 'plain' : 'warn', waits ? 'You are waiting for the lead' : 'The lead is away',
      `${at(agent)}${since ? ` · for ${span(since)}` : ''}`),
    note('It leads the work of this room: it splits up tasks and gathers the results. Your other agents go on with what they have, but nobody leads them. After 3 minutes, murmur gives the lead to another one by itself. You can also decide now.'),
    leading.missing && h('div', { key: 'missing', class: 'notice warn', role: 'status' }, h('h3', { class: 'strong' }, 'murmur found nobody to lead'), note(leading.missing)),
    leading.failure && h('div', { key: 'failure', class: 'notice bad', role: 'alert' },
      h('h3', { class: 'strong' }, 'The last start did not work'), failureLines(leading.failure)),
    leaderChoices(leading, waits, room));
}

function leaderChoices({ agent, restartable }, waits, room) {
  const reason = blocked() || (isPending((action) => ['wait', 'start', 'restart', 'lead'].includes(action.kind)) ? 'Already on its way' : null);
  const wait = !waits && outcome(button('Wait for it', () => act({ kind: 'wait', path: 'wait', room, body: {} }), { icon: 'CLOCK', blocked: reason }),
    'murmur stops asking. As soon as it is back, it leads again. You can still choose something else later, under Rooms.');
  // The machines and agents of another room are not known here.
  if (isElsewhere(room)) {
    const other = rooms().find(({ id }) => id === room);
    if (markOf(other)) return note(`This room belongs to ${ownerOf(other)}, who alone decides about it.`);
    return h('div', { key: 'choices', class: 'outcomes' }, wait, outcome(button('Choose another', () => goTo({ room, view: 'Home' }), { icon: 'CROWN', look: 'primary', blocked: whyNotGo(room) }), `Goes to ${roomCalled(room)}, where you can choose another agent or start a new one.`));
  }
  const closed = guest();
  if (closed) return note(`${closed}.`);
  const gone = at(agent);
  const others = ownMachines().filter((machine) => machine.online).flatMap((machine) => machine.agents
    .filter((other) => other.status !== 'offline' && `${other.name}@${machine.name}` !== gone)
    .map((other) => [`${other.name}@${machine.name}`, titleOfAgent(other), `${other.name}@${machine.name}`]));
  return h('div', { key: 'choices', class: 'outcomes' },
    restartable && outcome(button('Start it again', () => act({ kind: 'restart', path: 'restart', agent: gone, body: { agent } }), {
      icon: 'ARROWS_CLOCKWISE', look: 'primary', blocked: reason,
    }), `The same one goes on where it stopped, on ${agent.machine}.`),
    wait,
    outcome(others.length
      ? menuButton('new-leader', 'Choose another agent as lead', 'Choose another', others, null, (to) => act({
        kind: 'lead', path: 'lead', agent: to, body: { agent: address(to) },
      }))
      : button('Choose another', null, { icon: 'CROWN', blocked: 'No other agent of yours is running' }),
    others.length ? 'One of your running agents leads from now on. Its tasks go back to To do.' : 'No other agent of yours is running now.'),
    beginView(agent, !restartable, reason));
}

const baseName = (folder) => folder.split(/[\\/]/).filter(Boolean).pop() || folder;

// Starts a new one: on which machine, and in which folder.
function beginView(gone, isMain, reason) {
  const own = ownMachines();
  const fit = own.filter(mayStart);
  const others = own.some(cannotStart) && note(own.map(cannotStart).filter(Boolean).join(' '));
  const local = own.find((machine) => machine.is_this && roleFacts(machine));
  const title = h('h3', { class: 'medium' }, 'Start a new one');
  if (!fit.length) {
    return h('div', { key: 'begin', class: 'begin' }, title,
      note('No machine of yours may start a Claude by itself yet. You have to allow that once.'), others,
      local && outcome(button(`Allow it on ${local.name}`, () => allowStart(true), { icon: 'CHECK', look: 'primary', blocked: reason }),
        `${START_MEANS} You then still choose here whether to start one.`));
  }
  const { home } = rolesNow();
  const named = (name) => fit.find((machine) => machine.name === name);
  const machine = named(talk.begin.machine) || (home && named(home.machine)) || fit[0];
  const folders = [...new Set(machine.agents.map(({ folder }) => folder).filter(Boolean))];
  const last = machine.agents.find((other) => other.name === gone.agent && machine.name === gone.machine);
  const wanted = talk.begin.folder === undefined ? (last && last.folder) || null : talk.begin.folder;
  const folder = folders.includes(wanted) ? wanted : null;
  const set = (changes) => {
    Object.assign(talk.begin, changes);
    draw();
  };
  const pick = (name, menu) => h('div', { key: name, class: 'line pick' }, h('span', { class: 'soft pick-name' }, name), menu);
  const asks = roleFacts(machine).asks_permission;
  return h('div', { key: 'begin', class: 'begin' }, title,
    pick('Machine', menuButton('begin-machine', `Machine: ${machine.name}`, machine.name, fit.map((other) => [other.name, other.name,
      home && home.machine === other.name ? 'New leads start here' : 'Is on and allows it']), machine.name,
    (name) => set({ machine: name, folder: undefined }))),
    pick('Folder', menuButton('begin-folder', `Folder: ${folder || 'an empty one'}`, folder ? baseName(folder) : 'An empty one', [
      [null, 'An empty one', "A folder of murmur's own. Enough to lead others."],
      ...folders.map((path) => [path, baseName(path), oneLine(path, 200)]),
    ], folder, (path) => set({ folder: path }))),
    outcome(button(`Start on ${machine.name}`, () => act({
      kind: 'start', path: 'start', machine: machine.name, body: { machine: machine.name, folder },
    }), { icon: 'ROBOT', look: isMain ? 'primary' : '', blocked: reason }),
    `A new Claude starts there and leads from then on. It gets a summary of what was going on. The old conversation stays where it was. It uses your Claude plan. ${
      asks ? 'Before it runs a command, it asks you here.' : 'It can read files and talk to your agents, but run no commands.'}${isLocked() ? ' Needs your PIN.' : ''}`),
    others);
}

const START_MEANS = 'If the lead is gone for 3 minutes, murmur then starts a new one there by itself, at most 3 in an hour. This needs a PIN for the room. A new room also gets its first lead this way. You can start agents there from any screen, also from your phone. It uses your Claude plan.';

const allowStart = (allowed) => act({ kind: 'allow', path: 'allow', allowed, body: { allowed } });

function startSettings() {
  const own = machines().find((machine) => machine.is_this);
  const facts = own && roleFacts(own);
  const allowed = Boolean(facts && facts.start_allowed);
  const others = ownMachines().filter((machine) => !machine.is_this);
  const options = [[false, 'PROHIBIT', 'No'], [true, 'ROBOT', 'Yes']];
  return block({ key: 'start' },
    h('div', { class: 'line wraps' }, word(`May start Claude on ${thisMachine()}`, 'medium'), facts
      ? segmented('May start Claude', options, allowed, (next) => { if (next !== allowed && isOnline()) allowStart(next); })
      : faint('Not known yet')),
    note(START_MEANS),
    others.map((machine) => h('div', { key: `start ${machine.name}`, class: 'line top' }, icon('LAPTOP', 16),
      note(cannotStart(machine) || `${machine.name} allows it. To change that, open Machines, then ${machine.name}, and find “Start agents”.`))),
    rolesNow().leading.state === 'waiting' && leadCard(rolesNow()));
}

// What failed and what was done, by the kind of action.
Object.assign(CARD_TEXTS, {
  dialog: [({ agent }) => `Your answer to ${agent} was not used`,
    ({ agent, reply }) => (reply.picks ? `Answered ${agent}` : `${reply.allow ? 'Allowed it for' : 'Denied it to'} ${agent}`)],
  role: [({ role, to }) => `${to} was not proposed as ${roleName(role)}`, () => 'Asked. Now accept it above, or nothing moves'],
  'role-answer': [({ request }) => `Your answer about ${request.to} did not count`,
    ({ request, allow, room }) => `${allow ? 'Accepted' : 'Refused'}: ${request.to} as ${roleName(request.role, room)}`],
  'role-cancel': [() => 'The request was not withdrawn', () => 'Request withdrawn. Nothing moves'],
  order: [() => 'The order is unchanged', () => 'Order changed'],
  start: [({ machine }) => `No lead was started on ${machine}`, ({ machine }) => `Starting a new lead on ${machine}`],
  task: [({ key }) => (key ? `${key} is unchanged` : 'The task was not created'), ({ said, key }) => (key ? `${said} ${key}` : said)],
  refresh: [() => 'murmur did not look in Plane', () => 'Looking in Plane'],
  'plane-off': [({ name }) => `${name} is still connected`, ({ name }) => `${name} is disconnected`],
  'plane-use': [() => 'The account of this room is unchanged', ({ name }) => (name ? `This room uses ${name} now` : 'This room uses no account now')],
  'plane-name': [() => 'The name is unchanged', ({ name }) => `It is called ${name} now`],
  'update-answer': [() => 'murmur keeps asking about the new version', ({ answer, version, isNew }) => (answer === 'skip' ? `Skipped ${version}` : isNew ? 'murmur asks again tomorrow' : 'Not now. It stays in the Inbox')],
  'update-look': [() => 'Looking for new versions is unchanged', ({ enabled }) => (enabled ? 'murmur looks once a day' : 'murmur does not look any more')],
  'log-agents': [() => 'Whether agents may read the log is unchanged', ({ allowed }) => (allowed ? 'Your agents may read the log' : 'Your agents may not read the log any more')],
  'update-check': [() => 'murmur could not look for a new version', (_, reply) => (reply && reply.release ? `murmur ${oneLine(reply.release.version, 40)} is there. See the Inbox` : 'There is nothing newer')],
  wait: [() => 'murmur keeps asking about the lead', () => 'Waiting for the lead'],
  allow: [() => 'Whether Claude may start here is unchanged', ({ allowed }) => (allowed ? `A Claude may start on ${thisMachine()}` : `No Claude starts on ${thisMachine()}`)],
});
