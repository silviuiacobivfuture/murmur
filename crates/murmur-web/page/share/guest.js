// A borrowed room: what waits in it, its agents and what was said, and the conversation
// with one of them. It has nothing that the owner's machine would refuse.

const roomTitleOf = (one) => `Room of ${personOf(one.human)}`;

function openShared(key, agent = null) {
  shares.open = { key, agent };
  if (state.view !== 'Shared') openView('Shared');
  draw();
}

// How it is, in one sentence. The line on top and the lists say the same.
function stateOfShare(one) {
  if (one.is === 'ended') return 'Your access ended';
  const time = one.until ? leftOf(one.until, clockOfOwner(one)) : `until ${personOf(one.human)} ends it`;
  return `${YOU_MAY[one.level]}, ${time}`;
}

const signLine = (one) => h('div', { key: 'sign', class: `shared-line ${one.is === 'ended' ? 'over' : ''}`, role: 'note' }, sign(),
  h('p', { class: 'grow wrapped' }, `${roomTitleOf(one)}. ${stateOfShare(one)}`));

function awayLines_(one) {
  const away = one.machines.filter(({ is }) => is === 'away').map(({ machine }) => machine);
  if (one.is === 'coming') return h('p', { key: 'coming', class: 'line soft' }, icon('HOURGLASS', 18), `Looking at the machines of ${personOf(one.human)}`);
  return away.length > 0 && one.is !== 'ended' && h('div', { key: 'away', class: 'line top', role: 'status' }, icon('WIFI_SLASH', 18, 'warn'),
    h('p', { class: 'wrapped' }, `${away.join(' and ')} cannot be reached now. You can see and do nothing there until ${away.length === 1 ? 'it is' : 'they are'} back.${mayWrite(one) ? ' What you write here is kept.' : ''}`));
}

function sharedView() {
  const one = shares.open && sharedOne(shares.open.key);
  if (!one) return empty(SIGN, 'This room is not shared with you', 'Its owner ended it, or this page was loaded again.', line(button('Rooms', () => openView('Rooms'), { look: 'primary' })));
  if (one.is === 'ended') return endedView(one);
  return shares.open.agent ? agentView(one, shares.open.agent) : roomView(one);
}

const sharedHead = (title, about, ...more) => h('header', { class: 'line head' }, iconButton('ARROW_LEFT', 'Back', goBack),
  h('div', { class: 'lines grow' }, h('h1', { class: 'cut title shared' }, title), about && h('p', { class: 'small soft cut' }, about)), more);

function endedView(one) {
  const owner = personOf(one.human);
  const isOver = one.until && clockOfOwner(one) >= one.until;
  const kept = keptTexts(one);
  return [
    sharedHead(roomTitleOf(one), `room ${one.room_name}`),
    column('shared', WIDEST, h('div', { key: 'ended', class: 'block' }, h('h2', { class: 'line heading' }, icon('LOCK', 20, 'shared'), 'Access ended'),
      note(isOver ? `The time that ${owner} gave you is over. You do not see the agents of ${owner} any more.` : `${owner} ended your access to the room ${one.room_name}. You do not see the agents of ${owner} any more.`),
      note(`Your own agents in this room stay. If you still need access, ask ${owner}.`)),
    kept,
    line(button('OK', () => leaveShare(one), { look: 'primary', blocked: kept.length ? 'Discard your text first. You can copy it before' : null }))),
  ];
}

const FIRST_SAID = 6;
function roomView(one) {
  const items = itemsOf(one);
  const agents = agentsOfShared(one);
  const all = saidIn(one);
  const count = shares.open.count || FIRST_SAID;
  const owner = personOf(one.human);
  const title = mayAnswer(one) ? `Waits for you and ${owner}` : `Waits for ${owner}`;
  return [
    sharedHead(roomTitleOf(one), `room ${one.room_name} · ${one.machines.map(({ machine }) => machine).join(', ')}`),
    signLine(one),
    column('shared', WIDEST, awayLines_(one), keptTexts(one), ownersYes(one),
      items.length > 0 && section('waits', title, null, h('div', { class: 'home-cards' }, items.map((entry) => sharedCard(one, entry)))),
      one.is === 'open' && !items.length && h('p', { key: 'calm', class: 'line' }, icon('CHECK_CIRCLE', 18, 'good'), 'Nothing waits in this room'),
      agents.length > 0 && section('agents', `Agents of ${owner}`, null, h('div', { class: 'block rows' }, agents.map((found) => agentRow(one, found)))),
      one.is === 'open' && !agents.length && note(`${owner} has no agent there now.`),
      all.length > 0 && section('said', 'Latest messages', null, h('div', { class: 'shared-said' }, all.slice(0, count).map((entry) => saidLine(one, entry))),
        olderLine(one, null, all.length > count ? () => { shares.open.count = count + 20; draw(); } : null))),
  ];
}

// What was asked and needs the owner. The page is not told of a no, so it can be put away.
const ownersYes = (one) => {
  const all = shares.waits.filter(({ key }) => key === one.key);
  return all.length > 0 && section('yes', `Waits for ${personOf(one.human)}`, null, all.map((wait) => h('div', { key: `${wait.who} ${wait.danger}`, class: 'line wraps' }, icon('HOURGLASS', 18, 'shared'),
    h('div', { class: 'lines grow' }, word(wait.what, 'medium wrapped'), h('span', { class: 'small soft' }, `${ASKS[wait.danger]}: only ${personOf(one.human)} can allow this. Asked ${when(wait.at + state.skew)}`)),
    button('Hide', () => {
      shares.waits = shares.waits.filter((other) => other !== wait);
      draw();
    }, { 'aria-label': `Hide: ${wait.what}` }))));
};

function agentRow(one, { agent, machine, who }) {
  const seen = look('agent', agent.status);
  const title = oneLine(agent.title, 80) || agent.name;
  const draft = draftAt(draftKey(one, who));
  const about = draft.trim() ? `Draft: ${oneLine(draft, 80)}` : [lasting(seen.word, agent.since), oneLine(agent.activity, 120)].filter(Boolean).join(' · ');
  return row({ key: who, height: null, bleed: true, leads: true, 'data-item': '', name: `Open ${title}, ${who}, agent of ${personOf(one.human)}, ${about}` }, () => openShared(one.key, who),
    icon(seen.icon, 18, seen.tone), h('span', { class: 'lines grow' }, h('span', { class: 'line' }, word(title, 'medium shared'), h('span', { class: 'at' }, icon('LAPTOP', 14), h('span', { class: 'cut on' }, title === agent.name ? machine : who))),
      h('span', { class: 'small soft two-lines' }, about)));
}

// Everybody there is somebody else. Only in the room that is shown is it known who leads.
const lookShared = (one, who) => lookOf(who && one.room !== here.id ? 'agent@' : who, personOf(one.human));

function saidLine(one, { item, message }, who = null) {
  const author = writerAt(item, message);
  const isMine = !author && typeof item.by_guest === 'string' && isMe(item.by_guest);
  const to = receiverIn(message);
  const route = !author || author !== to ? (to === who ? '' : ` to ${to}`) : '';
  const whose = typeof item.by_guest === 'string' ? lookOfItem(item, author) : lookShared(one, author);
  const id = idOf(item.id);
  return h('article', { key: id, class: `shared-one ${whose.paint} ${isMine ? 'by-me' : ''}`, 'data-message': '', 'data-item': id, tabindex: -1 },
    h('p', { class: 'line wraps small' }, whoIcon(whose), h('span', { class: 'medium wrapped who-name' }, writerShared(one, item, message)), route && h('span', { class: 'wrapped' }, route), h('span', { class: 'faint', 'data-tip': exact(item.timestamp.millis) }, when(item.timestamp.millis))),
    messageSaid(id, message.text), filesShared(one, message));
}

// More of what is known, or the next page from the other machine.
function olderLine(one, machine, more) {
  const loads = viewsOf(one).filter((view) => !machine || view.machine === machine).map((view) => one.older.get(view.machine)).filter(Boolean);
  const failure = (loads.find((load) => load.failure) || {}).failure;
  if (!more && !mayHaveOlder(one, machine)) return h('p', { key: 'start', class: 'faint' }, 'This is the beginning.');
  return h('div', { key: 'older', class: 'line wraps' }, button('Show older messages', more || (() => loadOlderShared(one, machine)), { blocked: loads.some(({ isLoading }) => isLoading) ? 'Loading them' : notNow(one, machine) }),
    failure && h('span', { class: 'small bad', role: 'alert' }, `They did not load: ${clean(failure.message)}`));
}

function agentView(one, who) {
  const found = agentsOfShared(one).find((other) => other.who === who);
  const machine = address(who).machine;
  const owner = personOf(one.human);
  const items = itemsOf(one).filter(({ kind, item }) => (kind === 'approval' ? receiverIn(messageOf(item)) : kind === 'dialog' ? dialogFrom(item) : askerOf(item)) === who);
  const seen = found && look('agent', found.agent.status);
  const about = found ? [lasting(seen.word, found.agent.since), oneLine(found.agent.activity, 120)].filter(Boolean).join(' · ') : 'Not there now';
  return h('div', { key: `shared with ${who}`, class: 'fills' },
    sharedHead(who, `Agent of ${owner} · ${about}`, found && mayWrite(one) && actionMenu('shared-menu', `More for ${who}`, [{ name: 'Model and effort', about: 'Which model it uses, and how hard it thinks.', icon: 'LIGHTNING', blocked: notNow(one, machine), run: () => withScript(driveScript, ({ openTune }) => openTune(seatIn(one, found))) }, ...agentActs(one, found)])),
    signLine(one),
    h('div', { key: 'messages', id: 'messages', class: 'scroll edge messages', tabindex: 0, 'data-shared': who, 'aria-label': `Messages of ${who}` },
      found && olderLine(one, machine, null),
      saidIn(one, who).reverse().map((entry) => saidLine(one, entry, who)),
      found && mayWrite(one) && driveScript.made && driveScript.made.sharedRuns(seatIn(one, found)),
      awayLines_(one), !found && one.is === 'open' && !isAwayMachine(one, machine) && note(`${who} is not there any more. It has another name now, or it left the room.`),
      keptTexts(one), ownersYes(one), items.map((entry) => sharedCard(one, entry))),
    mayWrite(one) ? writeLine(one, found || { agent: { name: address(who).agent }, machine, who }, Boolean(found))
      : h('p', { key: 'foot', class: 'well shared-foot' }, mayAnswer(one) ? `Only ${owner} can write to this agent. You can answer its questions.` : `You can only view. ${owner} writes, answers and decides.`));
}
const isAwayMachine = (one, name) => one.machines.some(({ machine, is }) => machine === name && is !== 'open');

// What can be set and run in it, which only full access has.
const seatIn = (one, found) => latePart(driveScript, 'sharedSeat', one, found, refusalWords, personOf(one.human));

function writeLine(one, found, isThere) {
  const { who, machine } = found;
  const draft = draftKey(one, who);
  const text = draftAt(draft);
  const isSending = isAsked((action) => action.draft === draft);
  const why = (isSending && 'It is being sent') || notNow(one, machine) || (isThere ? null : 'This agent is not there now') || (text.trim() ? null : 'Write something first');
  const seat = isThere && text.startsWith('/') ? seatIn(one, found) : null;
  const write = (value) => {
    setDraft(draft, value, `Message to ${who}`);
    draw();
  };
  const send = () => {
    if (!isThere || why) return;
    if (seat && isCommand(text)) driveScript.made.runTyped(seat, text, { done: () => write(''), failed: draw });
    else if (!isCommand(text)) writeShared(one, found);
  };
  return h('div', { key: 'composer', class: `composer well shared-composer who-edge ${lookShared(one, who).paint}` },
    seat && driveScript.made.commandMenu(seat, text, write),
    h('div', { class: 'writes' }, h('span', { class: 'who-to' }, whoIcon(lookShared(one, who), 18)), h('textarea', {
      id: 'composer', rows: 2, value: text, readonly: isSending, placeholder: `Write to ${who}, for ${personOf(one.human)}`, 'aria-label': `Message to ${who}, for ${personOf(one.human)}`,
      oninput: (event) => write(event.target.value),
      onkeydown: (event) => {
        if (seat && driveScript.made.commandKey(event, seat, text, write)) return;
        // On a touch screen Enter makes a new line.
        if (event.key !== 'Enter' || event.shiftKey || event.isComposing || (isTouch.matches && !pressedCommand(event))) return;
        event.preventDefault();
        event.stopPropagation();
        send();
      },
    })),
    h('div', { class: 'line actions' }, h('span', { class: 'small soft grow noted wrapped' }, `It works with the account of ${personOf(one.human)}. Your name stands at the message.`),
      button('Send', send, { icon: 'PAPER_PLANE_RIGHT', look: 'primary', blocked: why })));
}
