// Agents that people ask each other for: the wish, the answer and what is lent. Both sides
// see the same list, and both can end it.

const wishes = {
  // By room: { list, failure, status }.
  rooms: new Map(),
};

async function loadWishes(room = here.id || '') {
  const known = wishes.rooms.get(room) || { list: [], failure: null, status: null };
  if (known.status === state.status) return;
  known.status = state.status;
  wishes.rooms.set(room, known);
  const before = JSON.stringify([known.list, known.failure]);
  try {
    const { wishes: list } = await call('asks/people', { ask: 'wishes' }, 25000, room);
    const named = (wish) => (wish.agent ? { ...wish, agent: at(wish.agent) } : wish);
    Object.assign(known, { list: (list || []).map(named), failure: null });
  } catch (failure) {
    // What was known stays.
    known.failure = failure;
  }
  if (JSON.stringify([known.list, known.failure]) !== before) draw();
}

function askedAgain() {
  for (const known of wishes.rooms.values()) known.status = null;
  loadInbox();
  loadShares(true);
  draw();
}

const wishAct = (kind, body, wish, room, more = {}) => ({ kind, path: 'asks/people', room, body, person: personOf(wish.person), after: askedAgain, ...more });

Object.assign(CARD_TEXTS, {
  'ask-agent': [({ person }) => `${person} did not get your request`, ({ person }) => `You asked ${person} for an agent. They have 7 days to answer`],
  'lend-agent': [({ person }) => `${person} did not get the agent`, ({ person, body }) => `${person} can use ${at(body.agent)} now`],
  'refuse-wish': [({ person }) => `${person} did not get your answer`, ({ person }) => `You said no to ${person}`],
  'end-wish': [() => 'It did not end', ({ done }) => done],
});

const wantedFor = ({ millis }) => (millis ? `Wanted for ${lengthOf(millis)}` : 'Wanted until one of you ends it');

// In the Inbox: who, what for and how long, and the answer.
function wishCard(wish, room = here.id || '') {
  const who = personOf(wish.person);
  const reason = blocked() || (isPending((action) => action.wish === idOf(wish.id)) && 'It is being sent');
  return h('section', { key: idOf(wish.id), class: 'block' },
    cardTitle(SIGN, 'guest', `${who} asks you for an agent`, `${who} is a person · ${when(wish.at)}`),
    h('p', { key: 'why', class: 'text' }, wish.why || 'The reason is hidden here. Enter your PIN to read it.'),
    note(`${wantedFor(wish)}. You choose the agent and what ${who} can do with it.`),
    h('div', { key: 'answer', class: 'line wraps' },
      button('Choose an agent', () => inRoom(room, () => openOverlay(lending(wish, room))), { icon: 'ROBOT', look: 'primary', blocked: reason }),
      button('Say no', () => openOverlay(refusing(wish, room)), { icon: 'X', look: 'danger', blocked: reason })));
}

// The agents of a room are known once it is shown.
function inRoom(room, then) {
  if (room && room !== here.id && rooms().length) {
    switchRoom(room);
    addDone('This is in another room. Open the request again here');
    return;
  }
  then();
}

const WISH_STATES = {
  waits: ['HOURGLASS', 'Waits for an answer', 'plain'], expired: ['CLOCK', 'Nobody answered in 7 days', 'plain'],
  refused: ['X', 'Refused', 'bad'], lent: ['CHECK_CIRCLE', 'Lent', 'good'], over: ['CLOCK', 'The time is over', 'plain'], ended: ['LOCK', 'Ended', 'plain'],
};

// The same question as for the access of a person, see `endAccess`.
const endsLent = (wish, room, end) => askChange({
  title: wish.is_yours ? `End your use of ${wish.agent}?` : `End the access of ${personOf(wish.person)} to ${wish.agent}?`, yes: 'End access now', isDanger: true,
  effects: { title: 'It counts at once:', lines: [
    wish.is_yours ? `You cannot write to ${wish.agent} any more` : `${personOf(wish.person)} cannot write to ${wish.agent} any more`,
    'What was read or sent cannot be taken back',
    'Work that an agent began goes on. To stop it, stop the agent',
    'To have it again, ask for it again',
  ] },
  run: () => act(wishAct('end-wish', { ask: 'end', wish: wish.id }, wish, room, end)),
});

function wishLine(wish) {
  const who = personOf(wish.person);
  const room = here.id || '';
  const isMine = wish.is_yours;
  const [glyph, label, tone] = WISH_STATES[wish.state] || WISH_STATES.ended;
  const isOpen = wish.state === 'waits' || wish.state === 'lent';
  const end = {
    wish: idOf(wish.id), done: wish.state === 'waits' ? 'You took your request back' : isMine ? `You do not use the agent of ${who} any more` : `${who} cannot use ${wish.agent} any more`,
  };
  const access = wish.agent && `${wish.agent} · ${LEVEL_NAMES[wish.level]} · ${wish.until ? `until ${endOfAccess(wish.until)}` : 'until one of you ends it'}`;
  const ended = wish.state === 'ended' && (wish.ended_by_you ? 'You ended it' : `${who} ended it`);
  const lent = isMine && wish.state === 'lent' && borrowed().find((one) => one.room === room && one.human === wish.person);
  const isWaiting = !isMine && wish.state === 'waits';
  return h('div', { key: idOf(wish.id), class: 'line top wraps person', 'data-item': '' }, icon(glyph, 18, tone),
    h('div', { class: 'lines grow' }, h('p', { class: 'medium wrapped' }, isMine ? `You asked ${who} for an agent` : `${who} asked you for an agent`),
      h('p', { class: 'small wrapped' }, `For: ${clean(wish.why)}`),
      access && h('p', { class: 'small wrapped shared' }, access),
      wish.answer && h('p', { class: 'small wrapped' }, `Answer: ${clean(wish.answer)}`),
      h('p', { class: 'small soft', 'data-tip': exact(wish.since) }, [ended || label, when(wish.since)].join(' · '))),
    h('div', { class: 'line wraps person-acts' },
      isWaiting && button('Choose an agent', () => openOverlay(lending(wish, room)), { look: 'primary', blocked: blocked() }),
      isWaiting && button('Say no', () => openOverlay(refusing(wish, room)), { blocked: blocked() }),
      lent && button('Open', () => openShared(lent.key, wish.agent), { look: 'primary', 'aria-label': `Open ${wish.agent}` }),
      isOpen && !isWaiting && button(wish.state === 'waits' ? 'Take back' : 'End', () => (wish.state === 'lent' ? openOverlay(endsLent(wish, room, end)) : act(wishAct('end-wish', { ask: 'end', wish: wish.id }, wish, room, end))), { blocked: blocked() })));
}

const FIRST_WISHES = 5;
function wishesPart() {
  loadWishes();
  const known = wishes.rooms.get(here.id || '');
  const { list, failure } = known;
  if (!list.length && !failure) return null;
  const count = known.count || FIRST_WISHES;
  return section('wishes', 'Agents that you lend each other', null,
    failure && h('p', { class: 'small bad wrapped', role: 'alert' }, `The newest may be missing: ${clean(failure.message)}`),
    h('div', { class: 'block' }, list.slice(0, count).map(wishLine)),
    list.length > count && line(button(`Show ${list.length - count} more`, () => {
      known.count = list.length;
      draw();
    })));
}

// A form with its own button at the end. `missing` says what it still needs.
const wishForm = (edit) => Object.assign(edit, {
  kind: 'wish', isSheet: true, room: edit.room, waiting: false, failure: null,
  submit: () => {
    if (!blocked() && !edit.waiting && !edit.missing()) edit.send();
  },
  view: () => [
    overlayTitle(edit.title),
    h('div', { key: 'body', class: 'scroll ask-about' }, edit.body(), edit.failure && h('div', { key: 'failure', role: 'alert' }, failureLines(edit.failure))),
    h('div', { key: 'ends', class: 'line ends wraps' }, button('Cancel', closeOverlay),
      button(edit.label(), edit.submit, { look: 'primary', blocked: blocked() || (edit.waiting ? 'Working on it' : edit.missing()) })),
  ],
});

function sendWish(edit, action) {
  Object.assign(edit, { waiting: true, failure: null });
  act({ ...action, refuse: (failure) => Object.assign(edit, { failure }) }).then((isDone) => {
    edit.waiting = false;
    if (isDone && state.overlay === edit) closeOverlay();
    draw();
  });
}

const WHY_LENGTH = 500;
const textOf_ = (edit, id, label, hint) => h('div', { key: id, class: 'checked' }, h('label', { for: id, class: 'small medium' }, label),
  h('textarea', {
    id, rows: 3, maxlength: WHY_LENGTH, placeholder: hint, value: edit.why, oninput: (event) => {
      edit.why = event.target.value;
      draw();
    },
  }));

const WISH_TIMES = [['hour', HOUR, '1 hour'], ['hours', 8 * HOUR, '8 hours'], ['week', 7 * DAY, '7 days'], ['open', null, 'Until one of us ends it'], ['other', null, ANOTHER]];
const timesOf = (edit, extra = []) => choiceOf('For how long?', 'radiogroup', [...extra, ...WISH_TIMES].map(([id, , label]) => offerOf('radio', 'time', id, edit.time === id, () => { edit.time = id; }, label)), edit.time === 'other' && lengthField(edit));
const timeIn = (edit, extra = []) => (edit.time === 'other' ? readLength(edit.other).millis : [...extra, ...WISH_TIMES].find(([id]) => id === edit.time)[1]);

// Asks a person of this room for an agent.
function askForAgent(person) {
  const edit = wishForm({
    title: `Ask ${person} for an agent`, room: here.id || '', why: '', time: 'open', label: () => 'Ask',
    missing: () => (!edit.why.trim() ? 'Say what the agent is for first' : lacksLength(edit) ? NO_LENGTH : null),
    body: () => [
      note(`${person} reads your reason. Then they say no, or choose one of their agents and what you can do with it.`),
      textOf_(edit, 'wish-why', 'What do you need the agent for?', 'For example: to check my plan for the shop'), timesOf(edit),
      note('You can work with the agent in this room. Both of you can end it at any time.'),
    ],
    send: () => sendWish(edit, wishAct('ask-agent', { ask: 'ask_agent', of: person, why: edit.why.trim(), millis: timeIn(edit) }, { person }, edit.room)),
  });
  wantFocus('wish-why');
  openOverlay(edit);
}

function refusing(wish, room) {
  const edit = wishForm({
    title: `Say no to ${personOf(wish.person)}?`, room, why: '', label: () => 'Say no', missing: () => null,
    body: () => [note(`${personOf(wish.person)} gets no agent, and reads what you write here.`), textOf_(edit, 'refuse-why', 'Why not? You can leave it empty', '')],
    send: () => sendWish(edit, wishAct('refuse-wish', { ask: 'refuse', wish: wish.id, why: edit.why.trim() }, wish, room, { wish: idOf(wish.id) })),
  });
  wantFocus('refuse-why');
  return edit;
}
