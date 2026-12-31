// Requests to move the main machine, or where new leads start. They are not
// approvals: only the Human can accept them, and they have an icon of their own.

// As in murmur-proto.
const ROLE_REQUEST = 10 * MINUTE;

const NO_ROLES = { main: null, page_url: null, order: [], home: null, leading: { state: 'none' } };
const rolesNow = () => (state.status && state.status.roles) || NO_ROLES;
const roleRequests = () => (state.status && state.status.role_requests) || [];
const requestFor = (role) => roleRequests().find((request) => request.role === role);
const roleFacts = (machine) => (machine.online && machine.facts && machine.facts.roles) || null;
const ownMachines = () => machines().filter((machine) => !machine.is_foreign);

const homeName = (room) => (isElsewhere(room) ? roomCalled(room) : state.status.room);
const roleName = (role, room) => (role === 'main' ? 'the main machine' : `the place for new leads of the room ${homeName(room)}`);

// What moves and what happens then, by role.
const MOVES = {
  main: ({ holder, to }) => [
    ['Moves', `This page, for all of your rooms. From then on ${to} serves it, and ${holder} does not.`],
    ['Then', `This page stops for a moment and goes on at ${to}. Your paired phones are taken along. Agents, rooms and messages stay where they are.`],
  ],
  home: ({ holder, to }) => [
    ['Moves', `Where a new lead of this room starts: on ${to}, and not on ${holder}.`],
    ['Then', 'The agent that leads now stays where it runs. So do all other agents, files and messages, and this page.'],
  ],
};

function answerRole(request, allow, room) {
  if (isSteady()) act({ kind: 'role-answer', path: 'answer', room, key: idOf(request.id), request, allow, body: { id: request.id, allow } });
}

const takeoverTitle = ({ role, to }, room) => (role === 'main' ? `Make ${to} the main machine?` : `Start new leads of the room ${homeName(room)} on ${to}?`);

function takeoverCard(request, room) {
  const { role, from, holder, to, at: since } = request;
  const title = takeoverTitle(request, room);
  const left = Math.ceil((since + ROLE_REQUEST - now()) / MINUTE);
  const side = (name, about, accepted) => h('div', { class: 'side' }, icon('DESKTOP', 20),
    h('span', { class: 'strong wrapped' }, name), h('span', { class: 'faint' }, about),
    h('span', { class: `small ${accepted ? 'good' : 'soft'}` }, accepted ? 'Accepted' : 'Not accepted yet'));
  return block({ key: `takeover ${idOf(request.id)}`, class: 'ask-card', 'aria-label': title },
    cardTitle('ARROWS_LEFT_RIGHT', 'warn', title,
      `Asked for on ${from}, ${when(since)} · ${left > 0 ? `open for about ${left} more min` : 'about to end'}`),
    h('div', { key: 'sides', class: 'sides' }, side(holder, 'has it now', request.holder_accepted),
      icon('ARROWS_LEFT_RIGHT', 24, 'plain'), side(to, 'would get it', request.receiver_accepted)),
    h('dl', { key: 'moves', class: 'moves' }, [...MOVES[role](request), ['If it fails', `${to} has a minute to take over. If it cannot, everything stays as it is.`]].map(([name, text]) =>
      h('div', { key: name }, h('dt', null, name), h('dd', null, text)))),
    takeoverAnswer(request, room));
}

function takeoverAnswer(request, room) {
  const { holder, to, holder_accepted: given, receiver_accepted: taken } = request;
  if (given && taken) {
    return h('div', { key: 'moving', class: 'line top' }, icon('HOURGLASS', 18, 'plain'), note('Both machines accepted. It is moving now, which takes up to a minute.'));
  }
  const key = idOf(request.id);
  const busy = isPending((action) => ['role-answer', 'role-cancel'].includes(action.kind) && action.key === key);
  const reason = blocked() || (busy ? 'Your answer is on its way' : null);
  const pin = needsPin(room);
  const accept = (label, text) => outcome(button(label, () => answerRole(request, true, room), {
    icon: 'ARROWS_LEFT_RIGHT', look: 'primary', blocked: reason,
  }), text + pin);
  const refuse = outcome(button('Refuse', () => answerRole(request, false, room), { icon: 'X', blocked: reason }),
    'Nothing changes, and the request ends on both machines.');
  const withdraw = () => outcome(button('Withdraw', () => act({
    kind: 'role-cancel', path: 'cancel', room, key, request, body: { id: request.id },
  }), { icon: 'X', blocked: reason }), `Nothing changes, and the request ends.${pin}`);
  const care = note('An agent can also ask for this. If you do not want it yourself, refuse it.');
  if (request.holder_away) {
    const alone = `${holder} cannot be reached and stays out of it. If it comes back, it finds ${to} in its place.`;
    if (request.is_page) return [h('div', { key: 'answers', class: 'outcomes' }, accept(`Accept without ${holder}`, alone), refuse), care];
    return [note(`${alone} Only you can accept this, on the page of ${to}.`), h('div', { key: 'answers', class: 'outcomes' }, withdraw())];
  }
  if (request.is_page) {
    return [h('div', { key: 'answers', class: 'outcomes' },
      accept('Accept for both machines', `One answer here is enough. ${holder} and ${to} both count as accepted, and it moves at once.`), refuse), care];
  }
  const own = thisMachine();
  const other = own === holder ? to : holder;
  if (request.is_side) {
    return [h('div', { key: 'answers', class: 'outcomes' }, accept(`Accept for ${own}`, (own === holder ? taken : given)
      ? `${other} accepted already, so it moves at once.`
      : `This is the answer of ${own} only. Nothing moves until you accept it in murmur on ${other} too.`), refuse), care];
  }
  return [
    note(`Accept it in murmur on ${[!given && holder, !taken && to].filter(Boolean).join(' and on ')}. You cannot accept it here.`),
    h('div', { key: 'answers', class: 'outcomes' }, withdraw()),
  ];
}

// Those of all rooms. What the status of the shown one says is newer.
function takeovers() {
  const others = waitingItems().filter(({ room, what }) => what.kind === 'role' && isElsewhere(room));
  const all = [...roleRequests().map((request) => ({ request })), ...others.map(({ room, what }) => ({ request: what.request, room }))];
  return [...new Map(all.reverse().map((one) => [idOf(one.request.id), one])).values()].reverse();
}

// Closes by itself once the request has ended.
function takeoverView({ key }) {
  const found = takeovers().find(({ request }) => idOf(request.id) === key);
  return found && [overlayTitle('A machine takes over'), takeoverCard(found.request, found.room)];
}

const holderStates = ({ machine, state: how, standing_in: other }) => ({
  missing: [`${machine} cannot be reached`, 'warn', `If ${machine} is away for 2 minutes, another machine takes over by itself.`],
  replaced: [`${other} stands in`, 'warn', `${machine} is away, so ${other} does its work. Once ${machine} is back for good, it asks you for it. If it never comes back, move this to ${other}.`],
  returning: [`${machine} is back`, 'plain', `${machine} was away. In a few minutes it asks you whether it gets this back.`],
  moving: ['Moving', 'plain', 'You accepted that it moves. This takes up to a minute.'],
}[how]);

// Said above every view while another machine does the work.
function standInText() {
  const { main } = rolesNow();
  if (!main || main.state !== 'replaced' || !main.standing_in) return null;
  return `${holderStates(main)[0]} for ${main.machine}`;
}
