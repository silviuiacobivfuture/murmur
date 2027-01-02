// What is on the screen of people on the net: the part in Rooms, and the cards in the
// Inbox.

const NET_STATES = {
  waits: ['HOURGLASS', 'Waits for an answer', 'plain'],
  away: ['WIFI_SLASH', 'Not reachable now. murmur tries again by itself', 'plain'],
  refused: ['X', 'Refused', 'bad'],
  ready: ['CHECK_CIRCLE', 'They said yes. You can enter the room', 'good'],
  coming: ['CHECK_CIRCLE', 'They said yes, and enter your room', 'good'],
  expired: ['CLOCK', 'Nobody answered in time', 'plain'],
  busy: ['PROHIBIT', 'They take no more requests now', 'bad'],
  name_taken: ['WARNING', 'Somebody in that room has your name. Ask again with another one', 'warn'],
  gone: ['X', 'They do not offer this any more', 'plain'],
};
const askedTitle = (asked) => (asked.is_agent ? `You asked ${personOf(asked.person)} for an agent in ${clean(asked.room)}` : `You asked to join ${clean(asked.room)}`);
const isOpenAsk = (asked) => ['waits', 'away', 'coming'].includes(asked.state);

function askedLines(asked) {
  const [glyph, label, tone] = NET_STATES[asked.state] || NET_STATES.gone;
  return [
    asked.why && h('p', { class: 'small wrapped' }, `For: ${clean(asked.why)}`),
    h('p', { class: 'line small wrapped', 'data-tip': exact(asked.since) }, icon(glyph, 14, tone), h('span', null, `${label} · ${when(asked.since)}`)),
    asked.answer && h('p', { class: 'small wrapped' }, `Answer: ${clean(asked.answer)}`),
  ];
}
const askedActs = (asked) => [
  asked.state === 'ready' && button('Enter the room', () => openOverlay(entering(asked)), { look: 'primary', blocked: blocked() }),
  button(isOpenAsk(asked) ? 'Take back' : 'Put away', () => act(aroundAct('net-back', 'back', { id: asked.id })), { blocked: blocked(), 'aria-label': `${isOpenAsk(asked) ? 'Take back' : 'Put away'}: ${askedTitle(asked)}` }),
];
const askedLine = (asked) => h('div', { key: asked.id, class: 'line top wraps person', 'data-item': '' }, h('div', { class: 'lines grow' }, h('p', { class: 'medium wrapped' }, askedTitle(asked)), askedLines(asked)),
  h('div', { class: 'line wraps person-acts' }, askedActs(asked)));

function personNear(one) {
  const isMine = (state.status?.humans || []).find((human) => human.is_you)?.is_owner;
  const name = one.name ? clean(one.name) : 'Somebody who shows no name';
  return h('div', { key: hex(one.machine), class: 'lines', 'data-item': '' },
    h('div', { class: 'line top wraps person' }, icon('USER', 20, 'guest'), h('div', { class: 'lines grow' }, h('p', { class: 'medium wrapped' }, name), h('p', { class: 'small soft wrapped' }, clean(one.account || one.address))),
      one.name && h('div', { class: 'line wraps person-acts' }, button('Ask for an agent', () => asksAgent(one), { icon: 'ROBOT', 'aria-label': `Ask ${name} for an agent`, blocked: blocked() || (isMine ? null : 'You can invite people only into a room of yours. Open one first') }))),
    one.rooms.map((room) => h('div', { key: room.id, class: 'line top wraps person' }, icon('STACK', 18, 'plain'),
      h('div', { class: 'lines grow' }, h('p', { class: 'medium wrapped' }, clean(room.name)), room.owner && h('p', { class: 'small soft' }, `Room of ${personOf(room.owner)}`), room.about && h('p', { class: 'small wrapped' }, clean(room.about))),
      rooms().some(({ id }) => id === room.id) ? faint('You are in it') : button('Ask to join', () => asksJoin(one, room), { 'aria-label': `Ask to join ${clean(room.name)}`, blocked: blocked() }))));
}

function foundPart() {
  const { people, silent, looking } = around;
  if (looking) return note('Looking on your net. This takes some seconds');
  if (!people) return null;
  return [
    people.length ? h('div', { key: 'found', class: 'block' }, people.map(personNear)) : note('Nobody on your net shows a name or a room.'),
    silent > 0 && note(`${plural(silent, 'other computer shows', 'other computers show')} nothing. Their people have no murmur, an older one, or did not turn this on.`),
  ];
}

function aroundPart() {
  loadAround();
  const { mine, failure, looking } = around;
  const isOn = Boolean(mine?.name);
  return section('around', 'People on your net', button(around.people ? 'Look again' : 'Look for people and rooms', lookAround, { icon: 'MAGNIFYING_GLASS', blocked: blocked() || (looking ? 'Looking already' : null) }),
    failure && h('div', { key: 'failure', role: 'alert' }, failureLines(failure)),
    foundPart(),
    mine && mine.asked.length > 0 && h('div', { key: 'asked', class: 'block' }, mine.asked.map(askedLine)),
    mine && h('div', { key: 'shown', class: 'block' },
      shownLine('find-me', 'People on my net can find me', isOn, isOn ? `They see the name ${clean(mine.name)}, and can ask you for an agent.` : 'Nobody sees you. If you turn it on, they see the name that you choose, and nothing else.',
        () => openOverlay(showingMe()), () => act(aroundAct('find-me', 'find_me', {}))),
      typeof mine.shown === 'boolean' && shownLine('show-room', `People on my net can see the room ${state.status.room}`, mine.shown, mine.shown ? 'They see its name, its description and your name, and can ask to join.' : 'Nobody sees it. If you turn it on, they see its name, its description and your name.',
        () => openOverlay(showingRoom()), () => act(aroundAct('show-room', 'show_room', { shown: false })))),
    mine && mine.blocked.length > 0 && h('div', { key: 'blocked', class: 'block' }, mine.blocked.map(({ source, name }) => h('div', { key: source, class: 'line wraps person' }, icon('PROHIBIT', 18, 'warn'),
      h('div', { class: 'lines grow' }, h('p', { class: 'medium wrapped' }, `You take no requests from ${clean(source)}`), h('p', { class: 'small soft' }, `Called ${clean(name)}`)),
      button('Take requests again', () => act(aroundAct('net-unblock', 'unblock', { source })), { blocked: blocked(), 'aria-label': `Take requests of ${clean(source)} again` })))));
}

function agreeing(knock, room) {
  const name = clean(knock.name);
  const home = knock.agent_for && clean(knock.agent_for);
  const edit = wishForm({
    title: home ? `Enter the room ${home} of ${name}?` : `Let ${name} into this room?`, room, password: '', label: () => (home ? 'Enter their room' : `Let ${name} in`),
    missing: () => (edit.password ? null : 'Enter your murmur password first'),
    body: () => [
      h('p', { key: 'who', class: 'wrapped strong' }, whoseIt(knock.source)),
      note(home ? `This machine enters their room. They get no agent by this. Their request comes again there, and you choose the agent and the access.`
        : `${name} can then write to agents in this room, and bring their own. They get no access to your agents by this. The invitation is for one machine and for 1 day.`),
      ...passwordOf(edit),
    ],
    send: () => sendWish(edit, { ...aroundAct('net-yes', 'yes', { knock: knock.id, password: takePassword(edit) }, { name, home, isSecret: true, patience: 90000, wish: idOf(knock.id) }), room }),
  });
  wantFocus('around-password');
  return edit;
}

function declining(knock, room) {
  const name = clean(knock.name);
  const edit = wishForm({
    title: `Say no to ${name}?`, room, why: '', block: false, label: () => (edit.block ? 'Say no and block' : 'Say no'), missing: () => null,
    body: () => [note(`${name} reads what you write here.`), textOf_(edit, 'refuse-why', 'Why not? You can leave it empty', ''),
      offerOf('checkbox', 'block', 'source', edit.block, (isOn) => { edit.block = isOn; }, 'Take no more requests from them', `It counts for ${clean(knock.source)}, under any name. They are not told.`)],
    send: () => sendWish(edit, { ...aroundAct('net-no', 'no', { knock: knock.id, why: edit.why.trim(), block: edit.block }, { name, wish: idOf(knock.id) }), room }),
  });
  wantFocus('refuse-why');
  return edit;
}

// In the Inbox: what somebody asks for, or the answer to a request of this Human.
function netCard({ knock, asked }, room = here.id || '') {
  if (asked) {
    return h('section', { key: asked.id, class: 'block' }, cardTitle('USER', 'guest', askedTitle(asked), 'On your net'), askedLines(asked), h('div', { key: 'answer', class: 'line wraps' }, askedActs(asked)));
  }
  const name = clean(knock.name);
  const reason = blocked() || (isPending((action) => action.wish === idOf(knock.id)) && 'It is being sent');
  return h('section', { key: idOf(knock.id), class: 'block' },
    cardTitle('USER', 'guest', knock.agent_for ? `${name} asks you for an agent` : `${name} asks to join this room`, `On your net, in no room with you · ${when(knock.at)}`),
    h('p', { key: 'who', class: 'strong wrapped' }, whoseIt(knock.source)),
    h('p', { key: 'why', class: 'text' }, clean(knock.why) || 'The reason is hidden here. Enter your PIN to read it.'),
    note(knock.agent_for ? `${wantedFor(knock)}, in their room ${clean(knock.agent_for)}. If you say yes, this machine enters that room. Then you choose the agent.` : 'If you say yes, they can enter the room once, with one machine.'),
    h('div', { key: 'answer', class: 'line wraps' },
      button('Say yes', () => inRoom(room, () => openOverlay(agreeing(knock, room))), { icon: 'CHECK', look: 'primary', blocked: reason }),
      button('Say no', () => inRoom(room, () => openOverlay(declining(knock, room))), { icon: 'X', look: 'danger', blocked: reason })));
}
