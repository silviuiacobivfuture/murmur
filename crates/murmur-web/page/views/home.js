// The first screen: what waits for the Human in all rooms, the map of who is there
// (in the folder map), and where to go on. Nothing here changes the room that is shown, except going
// to a place in another one.

// From this width on there are two columns.
const BESIDE = 860;
// Cards and answers that are shown at first. On a phone the rooms would
// otherwise be far below.
const firstCards = () => (isPhone() ? 3 : 5);
const FIRST_ANSWERS = 3;
const MORE = 10;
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
    look: [state.status.offers_permits && latePart(machinesScript, 'offerPart'), needsLook()],
    answers: [updatesPart(), answersPart(answers)],
    tasks: tasksPart(),
    quiet: state.guide && state.guide.quiet && lateView(lazy, 'guideLine'),
  };
  // What waits comes first, and the map has the whole width below it.
  const isWide = viewWidth() >= BESIDE;
  const pair = (left, right) => (isWide && left.some(Boolean) && right.some(Boolean)
    ? h('div', { class: 'line top beside' }, h('div', { class: 'column grow' }, left), h('div', { class: 'column aside' }, right))
    : h('div', { class: 'home-read' }, left, right));
  return [
    header(isNarrow() ? roomChoice() : 'Home', about.filter(Boolean).join(', '), newMessage(isNarrow())),
    column('home', null, open.length > 0 && wayToMap(), pair([...all.waiting, all.look], all.answers), latePart(mapScript, 'mapPart', viewWidth()), pair([all.tasks, all.quiet], [all.next])),
  ];
}

// What waits can fill the screen, so this says that the map is below it.
function wayToMap() {
  const count = allAgents().length;
  if (!count) return null;
  return h('div', { key: 'way to map', class: 'line' }, button(`Go to the map: ${plural(count, 'agent', 'agents')}`, () => {
    const map = document.querySelector('[data-key=map]');
    if (!map) return;
    map.scrollIntoView({ block: 'start' });
    // The arrow keys go on from there.
    map.querySelector('.map-agent[tabindex="0"]').focus({ preventScroll: true });
  }, { icon: 'ARROW_DOWN' }));
}

const atLeast = (number) => `${number}${inbox.more ? '+' : ''}`;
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

// What waits, whose it is, and the way to what the agent did before it asked. The
// keys act on the one that is marked. Only in the first the main button is filled
// and the names are strong.
function waitsView(entry, first, isTop) {
  const { room, room_name: name, what } = entry;
  const who = whoWaits(what);
  const made = waitingCard(entry, first);
  const whose = whoseRoom(room, name);
  // A message has it beside its answers.
  if (made && who && !(what.kind === 'approval' && !givenAnswer(idOf(what.item.id)))) made.append(h('div', { key: 'its work', class: 'its-work' }, itsWork(room, who)));
  return h('div', {
    key: keyOf(entry), id: `card ${keyOf(entry)}`, class: `waits ${isTop ? 'top' : ''}`, role: 'group', 'aria-label': titleOfWaiting(entry), tabindex: 0, 'data-item': '', 'data-card': keyOf(entry),
  }, whose, made);
}

const itsWork = (room, who) => button('See its work', () => goTo({ room, view: 'Work', who }), {
  icon: 'WRENCH', look: 'bare', blocked: whyNotGo(room), 'aria-label': `See the work of ${nameIn(who, room)}`, tip: 'V',
});

function waitingPart(open) {
  const shown = open.slice(0, firstCards() + unfolded.cards);
  const first = shown.find(({ what }) => what.kind === 'approval' && !isAnswering(what.item));
  return section('waiting', 'Waiting for you', null,
    inbox.failure && isOnline() && h('div', { key: 'failure', class: 'line wraps' }, icon('WARNING', 16, 'warn'),
      grow(h('p', { class: 'note' }, `Other rooms may have more: ${clean(inbox.failure.message)}`)), button('Try again', loadInbox)),
    rolesNow().leading.state === 'starting' && leadCard(rolesNow()),
    !open.length && nothingWaits(),
    h('div', { key: 'cards', class: `home-cards ${isSettling() ? 'settling' : ''}` }, shown.map((entry, index) => waitsView(entry, first && first.what.item, index === 0))),
    endedCards(),
    moreButton(open.length - shown.length, () => {
      unfolded.cards += MORE;
      draw();
    }),
    open.some(({ what }) => what.kind === 'approval')
      && note("If murmur asks you too often about messages, set the receiving agent's policy to Auto on its page. Messages from your other agents then reach it at once, and can start work before you have read them."));
}

function nothingWaits() {
  if (!inbox.items && !inbox.failure) return block({ key: 'none', class: 'awaited' }, faint('Looking in all rooms'));
  return block({ key: 'none' }, line(icon('CHECK_CIRCLE', 20, 'good'), word('Nothing waits for you', 'medium')),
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
  if (kind === 'context') return block({ key: keyOf({ room, what }) }, word(contextTitle(what.proposal), 'medium wrapped'), what.proposal.why && note(`Why: ${oneLine(what.proposal.why, 200)}`),
    line(button('Look at it', () => {
      if (room !== here.id) switchRoom(room);
      withScript(contextScript, ({ openProposal }) => openProposal(what.proposal));
    }, { blocked: whyNotGo(room) })));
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
    case 'context': return contextTitle(what.proposal);
    default: return `The lead ${nameIn(at(agent), room)} is away`;
  }
}

function contextTitle({ answer, human }) {
  if (answer) return 'Your proposal for a text has an answer';
  return human ? `${clean(human)} proposes a text for one of your agents` : 'One of your agents proposes a text';
}

// What does not go on by itself in the shown room. Each line leads to where it is
// solved.
function needsLook() {
  const stuck = openTasks().filter((task) => groupOf(task) === 'stuck');
  const lines = [...passwordProblems(), ...wishLines(), ...stoppedLines(), ...awayLines(), ...oldLines(), !isGuided() && roomLacks() && ['CROWN', `${state.status.room} is not ready`, `It needs ${roomLacks()}.`, () => openPart('state')], ...endedLines()].filter(Boolean);
  if (!stuck.length && !lines.length) return null;
  const showAll = () => {
    Object.assign(tasksHere(), { project: '', group: 'stuck' });
    openView('Tasks');
  };
  return section('look', 'Needs a look', stuck.length > MAX_HOME_TASKS && button(`All ${stuck.length}`, showAll, { 'aria-label': `All ${stuck.length} tasks that do not go on` }),
    block({ class: 'rows' }, stuck.slice(0, MAX_HOME_TASKS).map((task) => taskLine(task)),
      lines.map(([glyph, title, about, open, does]) => row({ key: title, height: null, bleed: true, leads: !does, name: [title, about].filter(Boolean).join(', ') }, open, icon(glyph, 18, 'warn'),
        h('span', { class: 'lines grow' }, word(title, 'medium'), about && h('span', { class: 'small soft' }, about)), does && faint(does)))));
}

// What the Human should know about their password without asking. Each leads to the settings.
function passwordProblems() {
  const { forgotten = [], is_behind: isBehind, others = [], guessed } = state.status.login || {};
  return [
    ...forgotten.map(({ machine, counts_at: at }) => [`A new password was chosen on ${machine}`, `It counts from ${exact(at)}. If that was not you, stop it.`]),
    ...(isBehind ? [['Your password changed while this machine was off', 'Enter the one from before the change here.']] : []),
    ...others.map((machine) => [`${machine} has another password`, 'Your machines should have one together.']),
    ...(guessed ? [[`Somebody tries passwords on ${guessed.machine}`, `The last wrong one came from ${guessed.from} at ${exact(guessed.at)}.`]] : []),
  ].map((texts) => ['LOCK', ...texts, openPassword]);
}
function openPassword() {
  openView('Settings');
  jumpLater('settings', 'password');
}

// Agents that do not work any more, and why.
const stoppedLines = () => machines().flatMap((machine) => machine.agents.map((agent) => [stoppedOf(machine, agent), at({ agent: agent.name, machine: machine.name })]))
  .filter(([stopped]) => stopped).map(([{ icon: glyph, word: how, about }, who]) => [glyph, `${nameIn(who)}: ${how.toLowerCase()}`, about, () => openConversation(who)]);

const ROLE_ENDS = {
  failed: 'You accepted it, but that machine did not take over. Ask again.',
  expired: 'Nobody answered the request in time. Ask again if you want it.',
  withdrawn: 'The request was withdrawn, or a machine went away.',
  overtaken: 'It was moved in another way.',
};

// Requests to move a role that ended, until they were seen.
const endedLines = () => ((state.status.roles || {}).ended || []).filter(({ id, how }) => ROLE_ENDS[how] && !isEndSeen(idOf(id))).map(({ id, role, to, how }) =>
  ['ARROWS_LEFT_RIGHT', role === 'main' ? `${to} is not the main machine` : `New leads do not start on ${to}`, ROLE_ENDS[how], () => seeEnd(idOf(id)), 'Mark as read']);

// Somebody else asks for an agent on a machine of this Human. The answer is in Agents.
const wishLines = () => machines().flatMap((machine) => startsOf(machine).now.filter(({ step }) => step === 'wished').map(({ wish }) =>
  ['HAND_PALM', `${oneLine((wish || {}).by || 'Somebody', 80)} asks for an agent`, `On ${machine.name}`, () => openView('Agents')]));

const awayLines = () => machines().filter(({ online }) => !online).map(({ name, queued }) => {
  const { since } = ((versionsNow() || {}).machines || []).find(({ machine }) => machine === name) || {};
  const about = [since && `Since ${span(since)}`, queued > 0 && `${plural(queued, 'message waits', 'messages wait')} for it`];
  return ['WIFI_SLASH', `${name} is offline`, about.filter(Boolean).join(' · '), () => openMachine(name)];
});

// Until the Human put them off, they have a card of their own.
function oldLines() {
  const { later, target, machines: all } = versionsNow() || {};
  return later ? all.filter(({ is_newest: isNewest, online }) => !isNewest && online).map(({ machine, version }) =>
    ['DOWNLOAD_SIMPLE', `${machine} has an old murmur`, `It has ${oneLine(versionName(version), 40)}, the newest is ${oneLine(target, 40)}`, () => openMachine(machine)]) : [];
}

function answersPart(all) {
  if (!all.length) return null;
  const shown = all.slice(0, FIRST_ANSWERS + unfolded.answers);
  return section('answers', 'New answers', button('Mark all as read', () => markRead(all, true), { blocked: blocked() }),
    block({ class: 'rows' }, shown.map(answerRow)),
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
    height: null, bleed: true, leads: true, ...options, tip: reason || options.tip,
    'aria-disabled': reason ? 'true' : null, 'data-why': reason ? '' : null,
  }, reason ? null : open, ...kids);
}

// Where the Human was last. On a phone one line has to do while something waits.
function continuePart(waiting) {
  const known = here.recent.filter(({ room, who }) => (room === here.id
    ? recipients().includes(who) || (sorted.byName.has(who) && !isRemoved(who)) : rooms().some(({ id }) => id === room)));
  const places = here.left ? [{ room: here.id, view: here.left }, ...known] : known;
  if (!places.length) return null;
  return section('continue', 'Continue', null,
    block({ class: 'rows' }, places.slice(0, isPhone() && waiting ? 1 : MAX_RECENT).map(continueRow)));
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
  const [glyph, tone] = who ? isShown || isGroup(who) ? conversationIcon(who) : ['ROBOT', 'plain'] : [iconOfView(view), 'plain'];
  return homeRow(room, { key: `${room} ${who || view}`, name: `Continue with ${title}, ${[who, about].filter(Boolean).join(', ')}` },
    () => goTo(place), icon(glyph, 18, tone), who ? agentName(who, { room }) : word(title, 'medium'), faint(about));
}
