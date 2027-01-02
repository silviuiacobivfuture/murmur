// Moving an agent to another room. One sheet says before what changes, and nothing
// happens without its yes. A move for a machine that is off waits until it is back.

const PATIENCE = 80000;
// Its machine wants a yes of its own first, see `openPermit`.
const MOVE_NEEDS_YES = ['control.not_allowed', 'proof.paused'];

// Without an agent or a room, the sheet asks for them first.
function openMove(who = null, room = null) {
  const sheet = { kind: 'move', isSheet: true, view: moveView, who, room, failure: null, waiting: false, password: '', needsPassword: false, sent: null };
  openOverlay(sheet);
  findFurther(sheet);
}
OVERLAY_FOCUS.move = (sheet) => (sheet.who && sheet.room ? 'move-later' : 'move-0');

// Why an agent cannot go to a room, or null.
function whyNotTo({ machine, agent }, room) {
  if (machine.is_foreign) return `Only ${otherOf(machine)} can move it`;
  if (isLead(`${agent.name}@${machine.name}`)) return LEAD_STAYS;
  if (room.is_shown) return 'It is here now';
  if (room.isFurther) return machine.is_this ? null : `${machine.name} does not serve this room yet. Log in there and choose it`;
  const { members } = room;
  return !machine.is_this && members && members.length > 0 && !members.some(({ id }) => hex(id) === hex(machine.id)) ? `${machine.name} does not serve this room yet. Log in there and choose it` : null;
}
const targetsOf = (sheet) => [...rooms().filter((room) => !room.is_shown), ...(sheet.further || []).filter(({ id }) => !rooms().some((room) => room.id === id))];

function moveView(sheet) {
  const found = sheet.who && agentAt(sheet.who);
  if (sheet.who && !found) return null;
  if (!found) return chooseMoved(sheet);
  const room = [...rooms(), ...(sheet.further || [])].find(({ id }) => id === sheet.room);
  if (found.machine.is_foreign) return notYours(sheet, found);
  if (isLead(sheet.who)) return [overlayTitle(`${titleOf(sheet.who)} stays here`), note(`${LEAD_STAYS}. If you close its Claude, murmur chooses another lead. Then you can move this agent.`), overlayButtons()];
  return room ? askMove(sheet, found, room) : chooseTarget(sheet, found);
}

const setSheet = (sheet, change) => () => {
  Object.assign(sheet, { failure: null }, change);
  wantFocus(OVERLAY_FOCUS.move(sheet));
};
const chosenRow = (index, name, why, run, ...kids) => row({ key: name, id: `move-${index}`, height: null, bleed: true, leads: !why, name: why ? `${name}, ${why}` : name, 'aria-disabled': why ? 'true' : null }, why ? null : run, ...kids);

function chooseMoved(sheet) {
  const own = machines().filter((machine) => !machine.is_foreign).flatMap((machine) => machine.agents.map((agent) => ({ machine, agent })));
  return [overlayTitle('Which agent moves?'),
    h('div', { key: 'agents', class: 'scroll ask-about' }, own.length ? h('div', { class: 'rows' }, own.map(({ machine, agent }, index) => {
      const to = `${agent.name}@${machine.name}`;
      const seen = agentLook(machine, agent);
      return chosenRow(index, `${titleOfAgent(agent)}, ${to}`, null, setSheet(sheet, { who: to }), icon(seen.icon, 18, seen.tone), agentName(to));
    })) : note('No agent of yours is in this room.')),
    overlayButtons()];
}

function chooseTarget(sheet, found) {
  const title = titleOf(sheet.who);
  const others = targetsOf(sheet);
  return [overlayTitle(`Move ${title} to which room?`),
    h('div', { key: 'rooms', class: 'scroll ask-about' }, others.length ? h('div', { class: 'rows' }, others.map((room, index) => {
      const why = whyNotTo(found, room);
      return chosenRow(index, `${room.name}${markOf(room) ? `, ${markOf(room)}` : ''}`, why, setSheet(sheet, { room: room.id }), icon('STACK', 20, markOf(room) ? 'guest' : 'plain'),
        h('span', { class: 'lines grow' }, h('span', { class: 'line' }, word(room.name, 'medium'), markOf(room) && word(markOf(room), 'small guest')), h('span', { class: 'small soft' }, why || (room.isFurther ? furtherWords(room) : onlineOf(room)))));
    })) : sheet.further && note('You have no other room yet.'), !sheet.further && note('Looking for your other rooms'),
    sheet.missed && note(`Rooms that only your other machines serve are missing here: ${sheet.missed.message}.`)),
    overlayButtons(button('New room', () => inTheRoom(({ roomEdit }) => roomEdit('create')), { icon: 'PLUS', blocked: blocked() || whyNotManage() }))];
}

// Its Human decides. When murmur can ask them, that is what this place is for.
const notYours = ({ who }, { machine }) => [overlayTitle(`${titleOf(who)} belongs to ${otherOf(machine)}`),
  note(`Only ${otherOf(machine)} can move this agent. Write to ${otherOf(machine)} if you want it in another room.`), overlayButtons()];

// What is different afterwards. Each is an icon, what it is about, what happens, and
// whether it is a warning.
function whatMoves(who, { machine, agent }, room) {
  const from = state.status.room;
  const { roles = [], project = null } = workOf(who) || {};
  const task = taskNow(who);
  const open = log.sorted.filter((item) => messageOf(item) && !FINAL.includes(item.state) && receiverOf(messageOf(item)) === who).length;
  const there = (room.members || []).find(({ id }) => hex(id) === hex(machine.id));
  const isTaken = there && there.agents.some(({ name }) => name === agent.name);
  const owner = ownerOf(room);
  return [
    !machine.online && ['WIFI_SLASH', `${machine.name} is offline`, `The move waits until ${machine.name} is back, for up to 7 days. Until then you can take it back.`, true],
    task && ['CHECK_SQUARE', `Task ${task.key}`, task.state === 'review' ? 'It waits for another reviewer.' : 'It goes back to To do. Another agent can take it.', true],
    open > 0 && ['PAPER_PLANE_RIGHT', plural(open, 'open message', 'open messages'), 'What did not reach it yet ends here.', true],
    ['CHAT_TEXT', 'Chats', `They stay in ${from}, where you can read them.`],
    (project || roles.length > 0) && ['WRENCH', [project && `Project ${project}`, roles.length > 0 && `${project ? 'role' : 'Role'} ${roles.join(', ')}`].filter(Boolean).join(', '), `They end here. In ${room.name} you choose them again.`],
    ['FILE', 'Context text', `Its own text stays here. The texts of ${room.name} count there.`],
    ['SHIELD_CHECK', 'Who can reach it', owner ? `${owner} and the agents in ${room.name}. They see its name and what it works on.`
      : `The agents in ${room.name}, and no more those in ${from}.${agent.policy.source === 'agent' ? ' Its own receive setting ends.' : ''} What is set there for ${machine.name} counts.`, Boolean(owner)],
    isTaken && ['PENCIL_SIMPLE', 'Name', `${room.name} has a ${agent.name} on ${machine.name} already. murmur gives this one a free name.`],
  ].filter(Boolean);
}
const taskNow = (who) => openTasks().find(({ state: how, worker, reviewer }) => (how === 'in_work' && worker && at(worker) === who) || (how === 'review' && reviewer && at(reviewer) === who));

function askMove(sheet, found, room) {
  const { machine } = found;
  const title = titleOf(sheet.who);
  const needsPassword = sheet.needsPassword || room.isFurther;
  const why = blocked() || whyNotTo(found, room) || (sheet.waiting && 'Working on it') || (needsPassword && !sheet.password && 'Enter your murmur password first') || null;
  const go = () => (room.isFurther ? enterFirst(sheet, room, (entered) => sendMove(sheet, found, entered)) : sendMove(sheet, found, room));
  const isClosed = sheet.failure && MOVE_NEEDS_YES.includes(sheet.failure.code);
  return [
    overlayTitle(`Move ${title} to ${room.name}?`),
    // Above the list, which can be longer than the screen.
    sheet.failure && h('div', { key: 'failure', class: 'lines', role: 'alert' }, failureLines(sheet.failure),
      isClosed && line(button('Allow it', () => openPermit(machine.name, 'control', go), { icon: 'HAND_PALM' }))),
    h('div', { key: 'about', class: 'scroll ask-about' },
      h('p', { class: 'line move-way' }, icon('STACK', 18), word(state.status.room, 'soft'), h('span', { class: 'arrow-between', 'aria-hidden': 'true' }, '→'), h('span', { class: 'hidden' }, 'to'),
        icon('STACK', 18, markOf(room) ? 'guest' : 'plain'), word(room.name, 'strong'), markOf(room) && word(markOf(room), 'small guest')),
      h('ul', { class: 'move-list' }, whatMoves(sheet.who, found, room).map(([glyph, name, about, isWarning]) => h('li', { key: glyph }, icon(glyph, 18, isWarning ? 'warn' : 'plain'),
        h('div', { class: 'lines' }, h('span', { class: 'medium' }, name), h('span', { class: 'soft' }, about))))),
      note('Its Claude session, its folder and the work in that session stay as they are.'),
      room.isFurther && note(room.state.waits ? `No machine of ${room.name} is on. ${machine.name} comes in by itself once one is, until ${exact(room.state.waits.until)}. Move the agent after that.`
        : `${machine.name} does not serve ${room.name} yet. With your password, murmur adds it first.`),
      needsPassword && checkedField('move-password', 'Murmur password', sheet.password, (value) => { sheet.password = value; }, { type: 'password', autocomplete: 'off', help: `${machine.name} wants it, because only you know it.` })),
    !machine.is_this && h('p', { key: 'on', class: 'line soft' }, icon('LAPTOP'), h('span', null, `This is done on ${machine.name}.`)),
    h('div', { key: 'answers', class: 'line ends' }, button('Not now', closeOverlay, { id: 'move-later' }), targetsOf(sheet).length > 1 && button('Another room', setSheet(sheet, { room: null })),
      button(sheet.failure && !isClosed ? 'Try again' : 'Move', go, { id: 'move-yes', look: 'primary', blocked: why })),
  ];
}

// The request for the machine that has the agent. `via` is the room it is asked in.
function moveRequest(machine, agent, to, more = {}) {
  const change = { ask: 'move_agent', agent, to };
  return machine.is_this ? { path: 'asks/arrange', body: change }
    : { path: 'asks/control', patience: PATIENCE, body: { ask: 'do', machine: machine.name, change: { request: 'arrange', ...change }, ...more } };
}

function sendMove(sheet, { machine, agent }, room) {
  const title = titleOfAgent(agent);
  const from = { id: here.id, name: state.status.room };
  const { roles = [], project = null } = workOf(sheet.who) || {};
  const action = {
    kind: 'move', title, to: room.name, machine: machine.name, ...moveRequest(machine, agent.name, room.id, sheet.password ? { password: sheet.password } : {}),
    after: (reply) => {
      if (reply && reply.result === 'waits') return;
      const undo = () => moveBack({ title, name: agent.name, id: hex(machine.id), room, from, had: roles.length > 0 || Boolean(project) });
      // In place of the line that only says it.
      queueMicrotask(() => {
        notices.done = null;
        offerUndo(`${title} is in ${room.name} now`, undo);
      });
    },
  };
  Object.assign(sheet, { sent: action, failure: null, waiting: true, password: '' });
  act(action).then(() => {
    // Asked for in place of an error the first time.
    if (!sheet.failure || sheet.needsPassword || !['control.password_needed', 'proof.password'].includes(sheet.failure.code)) return;
    Object.assign(sheet, { failure: null, needsPassword: true });
    wantFocus('move-password');
  });
}

// It can have another name there, and so can its machine.
function moveBack({ title, name, id, room, from, had }) {
  const { members = [] } = rooms().find((one) => one.id === room.id) || {};
  const machine = members.find((one) => hex(one.id) === id);
  if (!machine) {
    addProblem(`${title} did not move back`, { code: 'page.move', message: `${room.name} does not show it yet`, why: 'its machine told nothing new since the move', fix: `open ${room.name} and move it from there` });
    draw();
    return;
  }
  const agent = machine.agents.find((one) => one.name === name) || machine.agents.find((one) => one.title === title) || { name };
  act({ kind: 'move', title, to: from.name, machine: machine.name, room: room.id, had, ...moveRequest(machine, agent.name, from.id) });
}

// Moves that wait for a machine that is off, or that it did not do.
function moveLines() {
  const all = movesWaiting();
  return all.length > 0 && section('moves', 'Moves that wait', null, block({ class: 'lines' }, all.map(moveLine)));
}

function moveLine({ id, agent, machine, to, since, change, needs_pin: needsPin, problem }) {
  const name = titleOf(`${agent}@${machine}`);
  const again = () => act({ kind: 'move', title: name, to: roomNamed(to), machine, path: 'asks/control', patience: PATIENCE, body: { ask: 'do', machine, change } });
  const about = needsPin ? `murmur was started again, so it needs your PIN once more.` : `${machine} is offline. This happens when it is back, until ${exact(since + 7 * DAY).split(',')[0]}.`;
  return h('div', { key: id, class: 'line top move-line' }, icon(problem ? 'WARNING' : 'CLOCK', 18, problem || needsPin ? 'warn' : 'plain'),
    h('div', { class: 'lines grow' }, word(`${name} moves to ${roomNamed(to)}`, 'medium'), problem ? failureLines(problem) : h('span', { class: 'small soft' }, about),
      line((problem || needsPin) && button(problem ? 'Try again' : 'Enter the PIN', again, { blocked: blocked() }),
        button('Take back', () => act({ kind: 'move-back', title: name, path: 'asks/control', body: { ask: 'take_back', id } }), { blocked: blocked(), 'aria-label': `Take back the move of ${name}` }))));
}

Object.assign(CARD_TEXTS, {
  move: [({ title }) => `${title} was not moved`, ({ title, to, machine, had }, reply) => (reply && reply.result === 'waits' ? `${title} moves to ${to} when ${machine} is back`
    : `${title} is in ${to} now${had ? '. Its roles and project did not come back' : ''}`)],
  'move-back': [({ title }) => `The move of ${title} was not taken back`, ({ title }) => `${title} stays here`],
});
