// That the room has no lead and murmur needs the Human, and where a Claude may start.

const mayStart = (machine) => Boolean(roleFacts(machine) && roleFacts(machine).start_allowed);

// Only if murmur needs something from the Human. Else it gives the room a lead by itself.
const isLeaderless = () => rolesNow().leading.state === 'away' && Boolean(rolesNow().lead_asks);

const LEAD_NEEDS = 'murmur gives a room its lead by itself, and needs you for that now. As soon as it is done, a lead starts. Your agents go on with what they have.';

function leadCard({ leading, lead_asks: asks }, room) {
  if (leading.state === 'starting') {
    return block({ key: 'lead', class: 'ask-card' },
      cardTitle('HOURGLASS', 'accent', `A new lead is starting on ${leading.machine}`, 'This takes up to 90 seconds'),
      note('It first reads what the old one was working on, and then leads your agents. You need not do anything.'));
  }
  if (leading.state !== 'away' || !asks) return null;
  return block({ key: 'lead', class: 'ask-card' },
    cardTitle('CROWN', 'warn', 'This room has no lead', 'murmur can start none'),
    leading.missing && h('div', { key: 'missing', class: 'notice warn', role: 'status' }, note(leading.missing)),
    leading.failure && h('div', { key: 'failure', class: 'notice bad', role: 'alert' },
      h('h3', { class: 'strong' }, 'The last start did not work'), failureLines(leading.failure)),
    note(LEAD_NEEDS),
    leadWayOut(asks, room));
}

// One button, for what helps.
function leadWayOut(asks, room) {
  // The machines of another room are not known here.
  if (isElsewhere(room)) {
    const other = rooms().find(({ id }) => id === room);
    if (markOf(other)) return note(`This room belongs to ${ownerOf(other)}. Only ${ownerOf(other)} can change that.`);
    return outcome(button('See what it needs', () => goTo({ room, view: 'Home' }), { icon: 'CROWN', look: 'primary', blocked: whyNotGo(room) }), `Goes to ${roomCalled(room)}, which says what to do.`);
  }
  const closed = guest();
  if (closed) return note(`${closed}.`);
  const own = ownMachines().sort((a, b) => b.is_this - a.is_this);
  const shut = asks === 'allow_start' && own.find((machine) => !startLack(machine) && !mayStart(machine));
  if (shut) {
    return outcome(button(`Allow starts on ${shut.name}`, () => (shut.is_this ? allowStart(true) : openPermit(shut.name, 'starts')), { icon: 'CHECK', look: 'primary', blocked: blocked() }),
      'murmur may then start a Claude there. It uses your Claude plan.');
  }
  const lacking = own.find((machine) => (startLack(machine) || [])[1]);
  if (lacking) return lackLine(lacking, startLack(lacking));
  return outcome(button('Open Machines', () => openView('Machines'), { icon: 'DESKTOP', look: 'primary' }), 'There you see what each machine needs.');
}

const baseName = (folder) => folder.split(/[\\/]/).filter(Boolean).pop() || folder;

// Each one has its own button, so nobody has to look for the place.
function startsOn(machine) {
  const { name } = machine;
  const lack = startLack(machine);
  if (lack) return lackLine(machine, lack);
  const may = mayStart(machine);
  return h('div', { key: `start ${name}`, class: 'line wraps' }, grow(note(may ? `${name} allows it.` : `${name} does not allow it yet.`)),
    button(may ? `Open ${name}` : `Allow it on ${name}`, () => (may ? openMachine(name) : openPermit(name, 'starts')), { small: true, blocked: blocked() }));
}

const START_MEANS = 'If the lead is gone for 3 minutes, murmur then starts a new one there by itself, at most 6 in a day. This needs a PIN for the room. A new room also gets its first lead this way. You can start agents there from any screen, also from your phone. It uses your Claude plan.';

const allowStart = (allowed) => act({ kind: 'allow', path: 'allow', allowed, body: { allowed } });

function startSettings() {
  const own = machines().find((machine) => machine.is_this);
  const facts = own && roleFacts(own);
  const allowed = Boolean(facts && facts.start_allowed);
  const others = ownMachines().filter((machine) => !machine.is_this);
  const options = [[false, 'PROHIBIT', 'No'], [true, 'ROBOT', 'Yes']];
  return block({ key: 'start' },
    h('div', { class: 'line wraps' }, word(`May start Claude on ${thisMachine()}`, 'medium'), facts
      ? segmented('May start Claude', options, allowed, (next) => { if (next !== allowed && isOnline()) allowStart(next); }, blocked())
      : faint('Not known yet')),
    note(START_MEANS),
    others.map(startsOn));
}

// What failed and what was done, by the kind of action.
Object.assign(CARD_TEXTS, {
  dialog: [({ agent }) => `Your answer to ${agent} was not used`,
    ({ agent, reply }) => (reply.picks ? `Answered ${agent}` : `${reply.allow ? 'Allowed it for' : 'Denied it to'} ${agent}`)],
  task: [({ key }) => (key ? `${key} is unchanged` : 'The task was not created'), ({ said, key, after }) => (key ? `${said} ${key}` : after ? null : said)],
  'task-give': [({ key }) => `${key} is there, but nobody has it yet`, ({ key, to }) => `Created ${key} and gave it to ${to}`],
  refresh: [() => 'murmur did not look in Plane', () => 'Looking in Plane'],
  'plane-off': [({ name }) => `${name} is still connected`, ({ name }) => `${name} is disconnected`],
  'plane-use': [() => 'The account of this room is unchanged', ({ name }) => (name ? `This room uses ${name} now` : 'This room uses no account now')],
  'plane-name': [() => 'The name is unchanged', ({ name }) => `It is called ${name} now`],
  'update-answer': [() => 'murmur keeps asking about the new version', ({ answer, version, isNew }) => (answer === 'skip' ? `Skipped ${version}` : isNew ? 'murmur asks again tomorrow' : 'Not now. It stays in the Inbox')],
  'update-look': [() => 'Looking for new versions is unchanged', ({ enabled }) => (enabled ? 'murmur looks once a day' : 'murmur does not look any more')],
  'start-windows': [() => 'How new agents start is unchanged', ({ shown }) => (shown ? 'New agents get a terminal window' : 'New agents run in the background')],
  'log-agents': [() => 'Whether agents may read the log is unchanged', ({ allowed }) => (allowed ? 'Your agents may read the log' : 'Your agents may not read the log any more')],
  'update-check': [() => 'murmur could not look for a new version', (_, reply) => (reply && reply.release ? `murmur ${oneLine(reply.release.version, 40)} is there. See the Inbox` : 'There is nothing newer')],
  allow: [() => 'Whether Claude may start here is unchanged', ({ allowed }) => (allowed ? `A Claude may start on ${thisMachine()}` : `No Claude starts on ${thisMachine()}`)],
});
