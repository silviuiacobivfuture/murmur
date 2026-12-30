// Requests to move the main machine, or where new leads start. They are not
// approvals: they have a colour, an icon and a place of their own, and only the
// Human can accept them.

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
  return card({ key: `takeover ${idOf(request.id)}`, class: 'ask-card takeover-card', 'aria-label': title },
    cardTitle('ARROWS_LEFT_RIGHT', 'takeover', title,
      `Asked for on ${from}, ${when(since)} · ${left > 0 ? `open for about ${left} more min` : 'about to end'}`),
    h('div', { key: 'sides', class: 'sides' }, side(holder, 'has it now', request.holder_accepted),
      icon('ARROWS_LEFT_RIGHT', 28, 'takeover'), side(to, 'would get it', request.receiver_accepted)),
    h('dl', { key: 'moves', class: 'moves' }, [...MOVES[role](request), ['If it fails', `${to} has a minute to take over. If it cannot, everything stays as it is.`]].map(([name, text]) =>
      h('div', { key: name }, h('dt', null, name), h('dd', null, text)))),
    takeoverAnswer(request, room));
}

function takeoverAnswer(request, room) {
  const { holder, to, holder_accepted: given, receiver_accepted: taken } = request;
  if (given && taken) {
    return h('div', { key: 'moving', class: 'line top' }, icon('HOURGLASS', 16, 'takeover'), note('Both machines accepted. It is moving now, which takes up to a minute.'));
  }
  const key = idOf(request.id);
  const busy = isPending((action) => ['role-answer', 'role-cancel'].includes(action.kind) && action.key === key);
  const reason = blocked() || (busy ? 'Your answer is on its way' : null);
  const pin = needsPin(room);
  const accept = (label, text) => outcome(button(label, () => answerRole(request, true, room), {
    icon: 'ARROWS_LEFT_RIGHT', look: 'primary takes', blocked: reason,
  }), text + pin);
  const refuse = outcome(button('Refuse', () => answerRole(request, false, room), { icon: 'X', blocked: reason }),
    'Nothing changes, and the request ends on both machines.');
  const withdraw = () => outcome(button('Withdraw', () => act({
    kind: 'role-cancel', path: 'cancel', room, key, request, body: { id: request.id },
  }), { icon: 'X', blocked: reason }), `Nothing changes, and the request ends.${pin}`);
  const care = note('An agent could have asked for this as well. Accept it only if you want it yourself.');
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
    note(`Accept it in murmur on ${[!given && holder, !taken && to].filter(Boolean).join(' and on ')}. It cannot be accepted here.`),
    h('div', { key: 'answers', class: 'outcomes' }, withdraw()),
  ];
}

// Those of all rooms. What the status of the shown one says is newer.
function takeovers() {
  const others = waitingItems().filter(({ room, what }) => what.kind === 'role' && isElsewhere(room));
  const all = [...roleRequests().map((request) => ({ request })), ...others.map(({ room, what }) => ({ request: what.request, room }))];
  return [...new Map(all.reverse().map((one) => [idOf(one.request.id), one])).values()].reverse();
}

// Above every view, since it is open for a short time only.
function takeoverBar() {
  const [first, ...more] = takeovers();
  if (!first) return null;
  const { request, room } = first;
  const title = takeoverTitle(request, room);
  const look = () => openOverlay({ kind: 'takeover', key: idOf(request.id) });
  if (isNarrow()) return noticeLine('takeover', 'ARROWS_LEFT_RIGHT', 'takeover', title, more.length && more.length + 1, look);
  return h('section', { key: `takeover ${idOf(request.id)}`, class: 'notice takeover-notice', 'aria-label': 'Takeover' },
    h('div', { class: 'line top asking' }, icon('ARROWS_LEFT_RIGHT', 18, 'takeover'), h('div', { class: 'lines grow' }, h('h2', { class: 'strong' }, title),
      note(request.holder_accepted && request.receiver_accepted ? 'It is moving now.' : `It would move there from ${request.holder}. Nothing moves until you accept it.`)),
    line(button(more.length ? `Look at it, ${more.length} more` : 'Look at it', look, { look: 'primary takes' }))));
}

// Closes by itself once the request has ended.
function takeoverView({ key }) {
  const found = takeovers().find(({ request }) => idOf(request.id) === key);
  return found && [overlayTitle('A machine takes over'), takeoverCard(found.request, found.room)];
}

const askRole = (role, to) => act({ kind: 'role', path: 'role', role, to, body: { role, to } });

// Why a machine cannot have a role now, or null.
function cannotTake(machine, role) {
  if (!machine.online) return `${machine.name} is offline`;
  const facts = roleFacts(machine);
  if (!facts) return `${machine.name} needs a newer murmur`;
  return role === 'main' && !facts.able ? `${machine.name} cannot serve the page` : null;
}

const holderStates = ({ machine, state: how, standing_in: other }) => ({
  missing: [`${machine} cannot be reached`, 'warn', `If ${machine} is away for 2 minutes, another machine takes over by itself.`],
  replaced: [`${other} stands in`, 'warn', `${machine} is away, so ${other} does its work. Once ${machine} is back for good, it asks you for it. If it never comes back, move this to ${other}.`],
  returning: [`${machine} is back`, 'plain', `${machine} was away. In a few minutes it asks you whether it gets this back.`],
  moving: ['Moving', 'takeover', 'You accepted that it moves. This takes up to a minute.'],
}[how]);

function roleSettings(role, name, about) {
  const holder = rolesNow()[role];
  const request = requestFor(role);
  const others = ownMachines().filter((machine) => !holder || machine.name !== holder.machine);
  const fit = others.filter((machine) => !cannotTake(machine, role));
  const whyNot = others.map((machine) => cannotTake(machine, role)).filter(Boolean);
  const how = holder && holderStates(holder);
  const closed = role === 'home' && guest();
  let change = null;
  if (request) change = button('Answer the request', () => openOverlay({ kind: 'takeover', key: idOf(request.id) }), { icon: 'ARROWS_LEFT_RIGHT', look: 'primary takes' });
  else if (fit.length && !closed) {
    change = menuButton(`role-${role}`, role === 'main' ? 'Move the main machine to another one' : 'Start new leads on another machine', 'Move to', fit.map((machine) =>
      [machine.name, machine.name, 'Asks you to accept it first. Nothing moves before that.']), null, (to) => askRole(role, to));
  }
  return [
    h('div', { key: role, class: 'line wraps machine-line' }, grow(word(name, 'medium'), holder ? word(holder.machine, 'strong') : faint('Not known yet'),
      how ? badge('DESKTOP', how[0], how[1]) : holder && !holder.is_chosen && faint('chosen by murmur')), change),
    note([about, how && how[2], closed && `${closed}.`, !closed && !fit.length && (whyNot.length
      ? `It cannot move now: ${whyNot.join(', ')}.` : 'You have no other machine in this room.')].filter(Boolean).join(' ')),
  ];
}

function orderSettings() {
  const { main, order } = rolesNow();
  const names = order.filter((name) => !main || name !== main.machine);
  if (!names.length) return null;
  const busy = isPending((action) => action.kind === 'order') ? 'Already changing' : null;
  const move = (index, by) => () => {
    const next = [...names];
    [next[index], next[index + by]] = [next[index + by], next[index]];
    act({ kind: 'order', path: 'order', body: { order: next } });
  };
  return [
    divider(),
    word(`If ${main ? main.machine : 'it'} is away`, 'medium'),
    note('After 2 minutes, the first of these that is on takes over by itself, and murmur tells you.'),
    names.map((name, index) => h('div', { key: `order ${name}`, class: 'line' }, faint(`${index + 1}.`), grow(word(name)),
      iconButton('ARROW_UP', `Move ${name} up`, move(index, -1), { blocked: blocked() || busy || (index ? null : 'It is the first already') }),
      iconButton('ARROW_DOWN', `Move ${name} down`, move(index, 1), { blocked: blocked() || busy || (index < names.length - 1 ? null : 'It is the last already') }))),
  ];
}

const mainSettings = () => card({ key: 'main machine' },
  roleSettings('main', 'Main machine', 'It serves this page for all of your rooms, to phones and browsers. Best is the one that is on the most.'),
  orderSettings());
const leadSettings = () => [
  card({ key: 'home machine' },
    roleSettings('home', 'New leads start on', 'Unless you choose another machine when you start one. It need not be the main machine.')),
  startSettings(),
];

// One quiet line above every view while another machine does the work.
function standInLine() {
  const { main } = rolesNow();
  if (!main || main.state !== 'replaced' || !main.standing_in) return null;
  const [text, tone, about] = holderStates(main);
  return h('div', { key: 'stand-in', class: 'line whose' }, badge('DESKTOP', `${text} for ${main.machine}`, tone, about));
}
