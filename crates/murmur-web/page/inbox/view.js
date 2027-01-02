// The Inbox: all that waits for the Human, in all rooms, and below it what is new and
// where to go on. Nothing here changes the room that is shown, except going to a place
// in another one. Claude's card is in claude.js, the groups are in groups.js.

// From this width on there are two columns.
const BESIDE = 860;
// Cards and answers that are shown at first.
const FIRST_CARDS = 8;
const FIRST_ANSWERS = 3;
const MORE = 10;

function inboxView() {
  const open = inSections(blocking());
  const answers = newAnswers();
  const waits = open.length + (sharedPart('sharedCount') || 0);
  const about = [waits && `${atLeast(waits)} waiting`, answers.length && plural(answers.length, 'new answer', 'new answers')];
  const side = [answersPart(answers), answeredPart(), continuePart(waits)];
  const isWide = viewWidth() >= BESIDE && side.some(Boolean);
  const all = [isGuided() && lateView(lazy, 'guidePart'), runningPart(), waitingPart(open), tasksPart(), state.guide && state.guide.quiet && lateView(lazy, 'guideLine')];
  return [
    header(isNarrow() ? roomChoice() : nameOfView('Home'), about.filter(Boolean).join(', '), newMessage(isNarrow())),
    column('home', null, open.length > 1 && choiceLine(open), isWide
      ? h('div', { class: 'line top beside' }, h('div', { class: 'column grow' }, all), h('div', { class: 'column aside' }, side))
      : h('div', { class: 'home-read' }, all.slice(0, 3), side, all.slice(3))),
  ];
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

// What a group has besides its cards: what can wait, and what leads to another place.
function besideCards(id) {
  if (id === 'change') return [rolesNow().tells_starts && latePart(machinesScript, 'toldPart'), state.status.offers_permits && latePart(machinesScript, 'offerPart'), linesPart('wishes', wishLines())];
  return id === 'murmur' ? [rolesNow().leading.state === 'starting' && leadCard(rolesNow()), updatesPart(), needsLook()] : [];
}

function choiceLine(open) {
  const { left, fits } = sifted(open);
  return h('div', { key: 'choice', class: 'line wraps choice-line' }, sieveLine(open, fits), pagerLine(left));
}

function waitingPart(open) {
  const { left } = sifted(open);
  keepPlace(left);
  const shown = isPhone() ? left.slice(placeIn(left), placeIn(left) + 1) : left.slice(0, FIRST_CARDS + unfolded.cards);
  const first = shown.find(({ what }) => what.kind === 'approval' && !isAnswering(what.item));
  const isOff = (id) => inbox.group && inbox.group !== id;
  const groups = SECTIONS.map(([id, glyph, tone, title, , about]) => {
    const cards = shown.filter((entry) => sectionOf(entry) === id);
    const count = left.filter((entry) => sectionOf(entry) === id).length;
    const beside = isOff(id) ? [] : besideCards(id).flat().filter(Boolean);
    if (!cards.length && !beside.length) return null;
    return h('section', { key: `group ${id}`, class: `section group-${id}`, 'aria-label': title },
      h('div', { class: 'line top part group-head' }, icon(glyph, 20, tone), h('div', { class: 'lines grow' },
        h('div', { class: 'line' }, heading(title), count > 0 && h('span', { class: 'count' }, count)), cards.length > 0 && h('p', { class: 'small soft' }, about))),
      cards.length > 0 && h('div', { key: 'cards', class: `home-cards ${isSettling() ? 'settling' : ''}` }, cards.map((entry) => waitsView(entry, first && first.what.item, entry === shown[0]))),
      id === 'between' && cards.length > 0 && talkFreely(cards),
      beside);
  });
  return [
    inbox.failure && isOnline() && h('div', { key: 'failure', class: 'line wraps' }, icon('WARNING', 16, 'warn'),
      grow(h('p', { class: 'note' }, `Other rooms may have more: ${clean(inbox.failure.message)}`)), button('Try again', loadInbox)),
    !open.length && !sharedPart('sharedCount') && !isGuided() && nothingWaits(),
    endedCards(), groups,
    !isPhone() && moreButton(left.length - shown.length, () => {
      unfolded.cards += MORE;
      draw();
    }),
    sharedPart('inboxPart'),
  ];
}

// The way out of too many questions about messages. It opens the sheet that says what
// changes, and asks for the PIN as everywhere.
function talkFreely(cards) {
  const isHere = cards.some(({ room }) => room === here.id) && !guest() && roomNow().approval !== 'auto';
  if (!isHere) return !isPhone() && note("If murmur asks you too often about messages, set the receiving agent's policy to Auto on its page. Messages from your other agents then reach it at once, and can start work before you have read them.");
  return h('div', { key: 'freely', class: 'line wraps' }, h('div', { class: 'grow' }, note('If murmur asks you too often about messages, let your agents talk to each other. Their messages then arrive at once, and can start work before you have read them.')),
    button('Let your agents talk to each other', () => propose({ change: 'approval', of: 'room', policy: 'auto' }), { blocked: blocked() }));
}

function nothingWaits() {
  if (!inbox.items && !inbox.failure) return block({ key: 'none', class: 'awaited' }, faint('Looking in all rooms'));
  return block({ key: 'none', class: 'calm' }, line(icon('CHECK_CIRCLE', 20, 'good'), word('Nothing waits for you', 'medium')),
    note('All that needs an answer from you comes here, from every room: questions of Claude, permissions, messages between agents, changes and tasks.'));
}

// What does not go on by itself in the shown room. Each line leads to where it is
// solved.
function needsLook() {
  const stuck = openTasks().filter((task) => groupOf(task) === 'stuck');
  const lines = [...deviceLines(), ...passwordProblems(), ...stoppedLines(), ...awayLines(), ...oldLines(), !isGuided() && roomLacks() && ['CROWN', `${state.status.room} is not ready`, `It needs ${roomLacks()}.`, () => openPart('state')]].filter(Boolean);
  if (!stuck.length && !lines.length) return null;
  const showAll = () => {
    Object.assign(tasksHere(), { project: '', group: 'stuck' });
    openView('Tasks');
  };
  return section('look', 'Needs a look', stuck.length > MAX_HOME_TASKS && button(`All ${stuck.length}`, showAll, { 'aria-label': `All ${stuck.length} tasks that do not go on` }),
    block({ class: 'rows' }, stuck.slice(0, MAX_HOME_TASKS).map((task) => taskLine(task)), lines.map(lookLine)));
}

function lookLine([glyph, title, about, open, does, beside]) {
  const line_ = lookRow([glyph, title, about, open, does]);
  return beside ? h('div', { key: title, class: 'line wraps look-line' }, h('div', { class: 'grow' }, line_), beside) : line_;
}
const lookRow = ([glyph, title, about, open, does]) => row({ key: title, height: null, bleed: true, leads: !does, name: [title, about].filter(Boolean).join(', ') }, open, icon(glyph, 18, 'warn'),
  h('span', { class: 'lines grow' }, word(title, 'medium'), about && h('span', { class: 'small soft' }, about)), does && faint(does));
const linesPart = (key, lines) => lines.length > 0 && block({ key, class: 'rows' }, lines.map(lookLine));

// What the Human should know about their password without asking. Each leads to the settings.
function passwordProblems() {
  const { forgotten = [], is_behind: isBehind, others = [], guessed } = state.status.login || {};
  return [
    ...forgotten.map(({ machine, counts_at: at }) => [`A new password was chosen on ${machine}`, `It counts from ${exact(at)}. If that was not you, stop it.`]),
    ...(isBehind ? [['Your password changed on another machine', 'Enter the one from before the change here.']] : []),
    ...others.map((machine) => [`${machine} has another password`, 'Your machines should have one together.']),
    ...(guessed ? [[`Somebody tries passwords on ${guessed.machine}`, `The last wrong one came from ${guessed.from} at ${exact(guessed.at)}.`]] : []),
  ].map((texts) => ['LOCK', ...texts, openPassword]);
}
// Agents that do not work any more, and why.
const stoppedLines = () => machines().flatMap((machine) => machine.agents.map((agent) => [stoppedOf(machine, agent), at({ agent: agent.name, machine: machine.name })]))
  .filter(([stopped]) => stopped).map(([{ icon: glyph, word: how, about }, who]) => [glyph, `${nameIn(who)}: ${how.toLowerCase()}`, about, () => openConversation(who), null, latePart(ways, 'goOnPart', who)]);

// Devices that signed in on the page, until the Human says something about them.
const deviceLines = () => newDevices().map((one) => ['DEVICE_MOBILE', deviceTitle(one), `${when(one.at)}, from ${oneLine(one.from, 60)}. If that was not you, end it.`, () => openDevice(one)]);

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
    ['DOWNLOAD_SIMPLE', `${machine} has an old murmur`, `It has ${oneLine(versionName(version), 40)}, the newest is ${oneLine(target, 40)}${(machines().find(({ name }) => name === machine) || { facts: 1 }).facts ? '' : '. Run `murmur update` there once'}`, () => openMachine(machine)]) : [];
}

const MAX_HOME_TASKS = 5;
// On Home, below what waits for the Human, which has cards of its own.
function tasksPart() {
  // Those that do not go on are above, see `needsLook`.
  const all = byGroup(openTasks()).filter(([group]) => group !== 'stuck').flatMap(([, , list]) => list);
  if (!all.length) return null;
  return section('tasks', 'Tasks', button(`All ${all.length}`, () => openView('Tasks'), { 'aria-label': `All ${all.length} tasks` }),
    block({ class: 'rows' }, all.slice(0, MAX_HOME_TASKS).map((task) => taskLine(task))));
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
  const isRouter = !room;
  const title = `${isRouter ? 'The router' : nameIn(who, room)} answered you`;
  return homeRow(room, { key: keyOf(entry), name: `${title}, ${name}: ${oneLine(text, 200)}` }, () => {
    markRead([entry], true);
    if (isRouter) openView('Router');
    else goTo({ room, view: group ? 'Messages' : 'Work', who: group ? `@${group}` : who });
  }, icon('ROBOT', 18, 'agent'),
  h('span', { class: 'lines grow' },
    h('span', { class: 'line' }, isRouter ? h('span', { class: 'grow medium' }, title) : agentName(who, { room, after: 'answered you', grow: true }), h('span', { class: 'faint' }, when(item.timestamp.millis))),
    h('span', { class: 'small soft two-lines' }, oneLine(text, 240)), !isRouter && whoseRoom(room, name)));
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
  const look = who && lookOf(isShown || isGroup(who) ? who : 'agent@');
  const [glyph, tone] = look ? [look.icon, `who-sign ${look.paint}`] : [iconOfView(view), 'plain'];
  return homeRow(room, { key: `${room} ${who || view}`, name: `Continue with ${title}, ${[who, about].filter(Boolean).join(', ')}` },
    () => goTo(place), icon(glyph, 18, tone), who ? agentName(who, { room }) : word(title, 'medium'), faint(about));
}
