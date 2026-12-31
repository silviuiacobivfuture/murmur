// The first screen: what waits for the Human in all rooms, the rooms, and
// where to go on. Nothing here changes the room that is shown, except going
// to a place in another one.

// From this width on there are two columns.
const BESIDE = 900;
// Cards and answers that are shown at first. On a phone the rooms would
// otherwise be far below.
const firstCards = () => (isPhone() ? 3 : 5);
const FIRST_ANSWERS = 3;
const MORE = 10;
const MAX_WORKING = 5;
// How many more the Human wants to see. `whole` has the messages that are shown in full.
const unfolded = { cards: 0, answers: 0, whole: new Set() };

function homeView() {
  const open = blocking();
  const answers = newAnswers();
  const about = [open.length && `${atLeast(open.length)} waiting`, answers.length && plural(answers.length, 'new answer', 'new answers')];
  const all = {
    next: continuePart(open.length),
    // If nothing waits, there is only the list.
    waiting: [runningPart(), (open.length > 0 || !isGuided() || rolesNow().leading.state === 'starting') && waitingPart(open), isGuided() && lateView(lazy, 'guidePart')],
    look: needsLook(),
    answers: [updatesPart(), answersPart(answers)],
    tasks: tasksPart(),
    quiet: state.guide && state.guide.quiet && lateView(lazy, 'guideLine'),
    rooms: roomsPart(),
  };
  const isWide = viewWidth() >= BESIDE;
  return [
    header('Home', about.filter(Boolean).join(', '), newMessage(isPhone())),
    isWide
      ? column('home', null, h('div', { class: 'line top beside' },
        h('div', { class: 'column grow' }, all.waiting, all.look, all.answers, all.tasks, all.quiet), h('div', { class: 'column aside' }, all.next, workingPart(), all.rooms)))
      : column('home', WIDEST, all.next, all.waiting, all.look, all.answers, all.tasks, all.rooms, all.quiet),
  ];
}

const atLeast = (number) => `${number}${inbox.more ? '+' : ''}`;
const homePart = (key, title, action, ...kids) => h('section', { key, class: 'home-part' },
  h('div', { class: 'line part' }, grow(heading(title)), action), ...kids);
const moreButton = (left, more) => left > 0 && button(`Show ${left} more`, more, { key: 'more' });

// Names the room of something, if there are several.
function whoseRoom(id, name) {
  if (rooms().length < 2) return null;
  const mark = markOf(rooms().find((room) => room.id === id));
  return h('p', { class: 'line in-room' }, icon('STACK', 14, mark ? 'guest' : 'plain'),
    word(name, 'small medium'), mark && word(mark, 'small guest whose-mark'));
}

// The agent that waits, or null if it is the Human's own message.
function whoWaits({ kind, item, change }) {
  if (kind === 'change') return wisherOf(change);
  if (kind === 'approval') return authorOf(item, messageOf(item));
  if (kind === 'question') return askerOf(item);
  return kind === 'dialog' ? dialogFrom(item) : null;
}

// A card, whose it is, and the way to what the agent did before it asked. The keys
// act on the card that is marked.
function waitsView(entry, first) {
  const { room, room_name: name, what } = entry;
  const who = whoWaits(what);
  const made = waitingCard(entry, first);
  const whose = whoseRoom(room, name);
  if (made && who) {
    // There is room beside the buttons of most cards.
    const isBeside = what.kind === 'approval' || (isPermission(entry) && !isPhone());
    made.append(h('div', { key: 'its work', class: `its-work ${isBeside ? `up ${what.kind}` : ''}` }, button('See its work', () => goTo({ room, view: 'Work', who }), {
      icon: 'WRENCH', look: 'bare', small: true, blocked: whyNotGo(room), 'aria-label': `See the work of ${nameIn(who, room)}`, tip: 'V',
    })));
  }
  return h('div', {
    key: keyOf(entry), id: `card ${keyOf(entry)}`, class: 'waits', role: 'group', 'aria-label': titleOfWaiting(entry), tabindex: 0, 'data-item': '', 'data-card': keyOf(entry),
  }, whose, made);
}

function waitingPart(open) {
  const shown = open.slice(0, firstCards() + unfolded.cards);
  const first = shown.find(({ what }) => what.kind === 'approval' && !isAnswering(what.item));
  return homePart('waiting', 'Waiting for you', null,
    inbox.failure && isOnline() && h('div', { key: 'failure', class: 'line wraps' }, icon('WARNING', 16, 'warn'),
      grow(h('p', { class: 'note' }, `Other rooms may have more: ${clean(inbox.failure.message)}`)), button('Try again', loadInbox)),
    rolesNow().leading.state === 'starting' && leadCard(rolesNow()),
    !open.length && nothingWaits(),
    h('div', { key: 'cards', class: `home-cards ${isSettling() ? 'settling' : ''}` }, shown.map((entry) => waitsView(entry, first && first.what.item))),
    endedCards(),
    moreButton(open.length - shown.length, () => {
      unfolded.cards += MORE;
      draw();
    }),
    open.some(({ what }) => what.kind === 'approval')
      && note("If murmur asks you too often about messages, set the receiving agent's policy to Auto under Settings. Messages from your other agents then reach it at once, and can start work before you have read them."));
}

function nothingWaits() {
  if (!inbox.items && !inbox.failure) return card({ key: 'none', class: 'awaited' }, faint('Looking in all rooms'));
  return card({ key: 'none' }, line(icon('CHECK_CIRCLE', 20, 'good'), word('Nothing waits for you', 'medium')),
    note('Questions from your agents appear here, and messages between agents that need your approval, from every room.'));
}

function waitingCard({ room, what }, first) {
  const { kind, item, agent, since } = what;
  if (kind === 'approval') return approvalCard(item, item === first, room);
  if (kind === 'question') return questionCard(item, room);
  if (kind === 'dialog') return dialogCard(item, room);
  if (kind === 'change') return changeCard(what.change, room);
  if (kind === 'task') return taskCard(what, room);
  if (kind === 'versions') return versionsCard(what.versions, room);
  // Of another room only this much is known.
  return leadCard(room === here.id ? rolesNow() : { leading: { state: 'away', agent, since } }, room);
}

// What waits, in a few words.
function titleOfWaiting({ room, what }) {
  const { kind, item, agent } = what;
  switch (kind) {
    case 'approval': return `Allow ${writerIn(item, room)} to message ${nameIn(receiverOf(messageOf(item)), room)}?`;
    case 'question': return `${nameIn(askerOf(item), room)} asks you`;
    case 'dialog': return `${nameIn(dialogFrom(item), room)} ${dialogAsks(askOf(item))}`;
    case 'change': return wisherIn(what.change, room);
    case 'task': return taskTitle(what);
    case 'versions': return versionsTitle(what.versions);
    default: return `The lead ${nameIn(at(agent), room)} is away`;
  }
}

// The oldest of what waits, on one line above the other views of a small screen.
function waitingLine() {
  if (state.view === 'Home') return null;
  const open = blocking().filter(({ what }) => !(what.item && isAnswering(what.item)));
  if (!open.length) return null;
  const [first] = open;
  const place = rooms().length > 1 ? ` · ${first.room_name}` : '';
  const text = `${titleOfWaiting(first)}${place}`;
  const [glyph, tone] = first.what.kind === 'versions' ? ['ARROWS_CLOCKWISE', 'update'] : ['BELL_RINGING', 'warn'];
  return noticeLine('waiting', glyph, tone, text, atLeast(open.length), () => openView('Home'));
}

// A notice on one line that can be pressed as a whole.
// The kinds of a line are named after what it is about.
const KINDS_OF_TONE = { update: ['versions', 'versions'], warn: ['warn', 'urgent'] };
const noticeLine = (key, glyph, tone, text, count, open) => h('button', {
  key, type: 'button', class: `notice ${(KINDS_OF_TONE[tone] || [tone])[0]} notice-row`, 'aria-label': count ? `${text}, ${count} waiting` : text, onclick: open,
}, icon(glyph, 18, tone), word(text, 'medium grow'), Boolean(count) && h('span', { class: `count ${(KINDS_OF_TONE[tone] || [0, tone])[1]}` }, count));

// What does not go on by itself in the shown room. Each line leads to where it is
// solved.
function needsLook() {
  const stuck = openTasks().filter((task) => groupOf(task) === 'stuck');
  const lines = [...awayLines(), ...oldLines(), !isGuided() && roomLacks() && ['CROWN', `${state.status.room} is not ready`, `It needs ${roomLacks()}.`, () => openPart('ready')]].filter(Boolean);
  if (!stuck.length && !lines.length) return null;
  const showAll = () => {
    Object.assign(tasksHere(), { project: '', group: 'stuck' });
    openView('Tasks');
  };
  return homePart('look', 'Needs a look', stuck.length > MAX_HOME_TASKS && button(`All ${stuck.length}`, showAll, { look: 'bare', small: true, 'aria-label': `All ${stuck.length} tasks that do not go on` }),
    card({ class: 'home-rows' }, stuck.slice(0, MAX_HOME_TASKS).map((task) => taskLine(task)),
      lines.map(([glyph, title, about, open]) => row({ key: title, height: null, bleed: true, name: [title, about].filter(Boolean).join(', ') }, open, icon(glyph, 18, 'warn'),
        h('span', { class: 'lines grow' }, word(title, 'medium'), about && h('span', { class: 'small soft' }, about))))));
}

const awayLines = () => machines().filter(({ online }) => !online).map(({ name, queued }) => {
  const { since } = ((versionsNow() || {}).machines || []).find(({ machine }) => machine === name) || {};
  const about = [since && `Since ${span(since)}`, queued > 0 && `${plural(queued, 'message waits', 'messages wait')} for it`];
  return ['WIFI_SLASH', `${name} is offline`, about.filter(Boolean).join(' · '), () => openView('Settings')];
});

// Until the Human put them off, they have a card of their own.
function oldLines() {
  const { later, target, machines: all } = versionsNow() || {};
  return later ? all.filter(({ is_newest: isNewest, online }) => !isNewest && online).map(({ machine, version }) =>
    ['DOWNLOAD_SIMPLE', `${machine} has an old murmur`, `It has ${oneLine(versionName(version), 40)}, the newest is ${oneLine(target, 40)}`, () => openView('Settings')]) : [];
}

function answersPart(all) {
  if (!all.length) return null;
  const shown = all.slice(0, FIRST_ANSWERS + unfolded.answers);
  return homePart('answers', 'New answers', button('Mark all as read', () => markRead(all, true), { icon: 'CHECKS', look: 'bare', blocked: blocked() }),
    card({ class: 'home-rows' }, shown.map(answerRow)),
    moreButton(all.length - shown.length, () => {
      unfolded.answers += MORE;
      draw();
    }));
}

function answerRow(entry) {
  const { room, room_name: name, what: { item } } = entry;
  const who = answererOf(entry);
  const { team: group, text } = item.event.answer;
  const title = `${nameIn(who, room)} answered you`;
  return homeRow(room, { key: keyOf(entry), name: `${title}, ${name}: ${oneLine(text, 200)}` }, () => {
    markRead([entry], true);
    goTo({ room, view: group ? 'Messages' : 'Work', who: group ? `@${group}` : who });
  }, icon('ROBOT', 18, 'agent'),
  h('span', { class: 'lines grow' },
    h('span', { class: 'line' }, agentName(who, { room, after: 'answered you', grow: true }), h('span', { class: 'faint' }, when(item.timestamp.millis))),
    h('span', { class: 'small soft two-lines' }, oneLine(text, 240)), whoseRoom(room, name)));
}

// A row that leads to a place in a room.
function homeRow(room, options, open, ...kids) {
  const reason = whyNotGo(room);
  return row({
    height: null, bleed: true, ...options, tip: reason || options.tip,
    'aria-disabled': reason ? 'true' : null, 'data-why': reason ? '' : null,
  }, reason ? null : open, ...kids);
}

// Where the Human was last. On a phone one line has to do while something waits.
function continuePart(waiting) {
  const known = here.recent.filter(({ room, who }) => (room === here.id
    ? recipients().includes(who) || (sorted.byName.has(who) && !isRemoved(who)) : rooms().some(({ id }) => id === room)));
  const places = here.left ? [{ room: here.id, view: here.left }, ...known] : known;
  if (!places.length) return null;
  return homePart('continue', 'Continue', null,
    card({ class: 'home-rows' }, places.slice(0, isPhone() && waiting ? 1 : MAX_RECENT).map(continueRow)));
}

function continueRow(place) {
  const { room, view, who } = place;
  const isShown = room === here.id;
  const title = who ? titleOf(who, room) : view;
  const { drafts } = isShown ? talk : here.elsewhere.get(room) || newTalk();
  const about = [
    who && drafts.has(who) && !isEmptyDraft(drafts.get(who)) && 'Draft',
    rooms().length > 1 && roomCalled(room),
  ].filter(Boolean).join(' · ');
  const [glyph, tone] = who ? isShown || isGroup(who) ? conversationIcon(who) : ['ROBOT', 'plain'] : [VIEWS.find(([name]) => name === view)[1], 'plain'];
  return homeRow(room, { key: `${room} ${who || view}`, name: `Continue with ${title}, ${[who, about].filter(Boolean).join(', ')}` },
    () => goTo(place), icon(glyph, 18, tone), who ? agentName(who, { room }) : word(title, 'medium'), faint(about));
}

// Beside what waits: who is at work now in the room that is shown.
function workingPart() {
  const all = machines().filter(({ online }) => online).flatMap((machine) => machine.agents.filter(({ status }) => status === 'working').map((agent) => ({ machine, agent })));
  if (!all.length) return null;
  return homePart('working', 'Working now', all.length > MAX_WORKING && button(`All ${all.length}`, () => openView('Agents'), { look: 'bare', small: true }),
    card({ class: 'home-rows' }, all.slice(0, MAX_WORKING).map(({ machine, agent }) => {
      const to = `${agent.name}@${machine.name}`;
      const about = oneLine(agent.activity, 160) || 'Working';
      return row({ key: to, height: null, bleed: true, name: `${titleOfAgent(agent)}, ${to}, ${about}`, tip: `${to}\n${lasting('Working', agent.since)}` }, () => openAgent(to),
        icon('LIGHTNING', 18, 'accent'), h('span', { class: 'lines grow' }, agentName(to), h('span', { class: 'small soft cut' }, about)));
    })));
}

function roomsPart() {
  const all = rooms();
  if (!all.length) return null;
  return homePart('rooms', all.length > 1 ? 'Rooms' : 'Room', null,
    card({ class: 'home-rows' }, all.map(roomRow)),
    !allAgents().length && !isGuided() && explainMissing({}));
}

// Leads to the agents of a room.
function roomRow(room) {
  const { id, name, waiting, is_shown: isShown } = room;
  const mark = markOf(room);
  const answers = newAnswers().filter((entry) => entry.room === id).length;
  const about = [onlineOf(room), answers && plural(answers, 'new answer', 'new answers')].filter(Boolean).join(' · ');
  return homeRow(id, {
    key: id, selected: isShown && rooms().length > 1, name: [name, mark, about, waiting && `${waiting} waiting`].filter(Boolean).join(', '),
  }, () => goTo({ room: id, view: 'Agents' }),
  icon('STACK', 18, mark ? 'guest' : 'plain'),
  h('span', { class: 'lines grow' },
    h('span', { class: 'line' }, word(name, 'medium'), mark && word(mark, 'small guest whose-mark')), faint(about)),
  waiting > 0 && badge('BELL_RINGING', `${waiting} waiting`, 'warn'));
}
