// What to do when the lead is away, and where a new one may start.

const mayStart = (machine) => Boolean(roleFacts(machine) && roleFacts(machine).start_allowed);

const isLeaderless = () => rolesNow().leading.state === 'away';

// Own agents that run now: who, and the title.
const otherLeads = (gone) => ownMachines().filter((machine) => machine.online).flatMap((machine) => machine.agents
  .filter((other) => other.status !== 'offline' && `${other.name}@${machine.name}` !== gone)
  .map((other) => [`${other.name}@${machine.name}`, titleOfAgent(other), `${other.name}@${machine.name}`]));

// On a machine where one can start now, this one first.
function startLead(leads = {}) {
  const fit = ownMachines().filter((machine) => !startLack(machine));
  const { name } = fit.find((machine) => machine.is_this) || fit[0] || {};
  return startAgent({ leads, ...(name && { machine: name }) });
}

function leadCard({ leading }, room) {
  const { state: how, agent, since, removed } = leading;
  if (how === 'starting') {
    return block({ key: 'lead', class: 'ask-card' },
      cardTitle('HOURGLASS', 'accent', `A new lead is starting on ${leading.machine}`, 'This takes up to 90 seconds'),
      note('It first reads what the old one was working on, and then leads your agents. You need not do anything.'));
  }
  if (how !== 'away' && how !== 'waiting') return null;
  const waits = how === 'waiting';
  const title = removed ? (waits ? 'Nobody leads this room for now' : 'This room has no lead') : waits ? 'You are waiting for the lead' : 'The lead is away';
  return block({ key: 'lead', class: 'ask-card' },
    cardTitle('CROWN', waits ? 'plain' : 'warn', title,
      removed ? `You removed ${at(agent)}${since ? ` ${span(since)} ago` : ''}` : `${at(agent)}${since ? ` · for ${span(since)}` : ''}`),
    note(removed ? 'Nobody gives out work here now.' : 'It leads the work of this room: it splits up tasks and gathers the results. Your other agents go on with what they have, but nobody leads them. After 3 minutes, murmur gives the lead to another one by itself. You can also decide now.'),
    leading.missing && h('div', { key: 'missing', class: 'notice warn', role: 'status' }, h('h3', { class: 'strong' }, 'murmur found nobody to lead'), note(leading.missing)),
    leading.failure && h('div', { key: 'failure', class: 'notice bad', role: 'alert' },
      h('h3', { class: 'strong' }, 'The last start did not work'), failureLines(leading.failure)),
    leaderChoices(leading, waits, room));
}

function leaderChoices({ agent, restartable, removed }, waits, room) {
  const reason = blocked() || (isPending((action) => ['wait', 'restart', 'lead'].includes(action.kind)) ? 'Already on its way' : null);
  const stop = (label, glyph, about) => outcome(button(label, () => act({ kind: 'wait', path: 'wait', room, body: {} }), { icon: glyph, blocked: reason }), about);
  const wait = () => stop('Wait for it', 'CLOCK', 'murmur stops asking. As soon as it is back, it leads again. You can still choose something else later, under Rooms.');
  // The machines and agents of another room are not known here.
  if (isElsewhere(room)) {
    const other = rooms().find(({ id }) => id === room);
    if (markOf(other)) return note(`This room belongs to ${ownerOf(other)}, who alone decides about it.`);
    return h('div', { key: 'choices', class: 'outcomes' }, !removed && wait(), outcome(button('Choose who leads', () => goTo({ room, view: 'Home' }), { icon: 'CROWN', look: 'primary', blocked: whyNotGo(room) }), `Goes to ${roomCalled(room)}, where you can start a new lead or choose another agent.`));
  }
  const closed = guest();
  if (closed) return note(`${closed}.`);
  const gone = at(agent);
  const others = otherLeads(gone);
  const own = ownMachines();
  return h('div', { key: 'choices', class: 'outcomes' },
    restartable && outcome(button('Start it again', () => act({ kind: 'restart', path: 'restart', agent: gone, body: { agent } }), {
      icon: 'ARROWS_CLOCKWISE', look: 'primary', blocked: reason,
    }), `The same one goes on where it stopped, on ${agent.machine}.`),
    // One button, and the sheet asks for the rest. Only if no machine can, each says what it needs.
    own.every(startLack) ? [h('h3', { key: 'none', class: 'strong' }, 'No machine can start a new one now'), own.map((machine) => lackLine(machine, startLack(machine)))]
      : outcome(button(removed ? 'Start a new lead' : 'Start a new one', () => startLead(), { icon: 'ROBOT', look: restartable ? '' : 'primary', blocked: reason }), 'You choose where. It gets a summary of what was going on, and leads from then on.'),
    others.length > 0 && outcome(menuButton('new-leader', 'Choose another agent as lead', 'Choose another agent', others, null, (to) => act({
      kind: 'lead', path: 'lead', agent: to, body: { agent: address(to) },
    })), 'One of your running agents leads from now on. Its tasks go back to To do.'),
    !waits && (removed ? stop('Nobody for now', 'PROHIBIT', 'murmur stops asking. You can choose somebody later, under Rooms.') : wait()));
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
  wait: [() => 'murmur keeps asking about the lead', () => 'Waiting for the lead'],
  allow: [() => 'Whether Claude may start here is unchanged', ({ allowed }) => (allowed ? `A Claude may start on ${thisMachine()}` : `No Claude starts on ${thisMachine()}`)],
});
