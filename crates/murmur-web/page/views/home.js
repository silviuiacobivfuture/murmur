// The first screen: what waits for the Human in all sessions, the sessions, and
// where to go on. Nothing here changes the session that is shown, except going
// to a place in another one.

// From this width on there are two columns.
const BESIDE = 900;
// Cards and answers that are shown at first. On a phone the sessions would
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
    waiting: waitingPart(open),
    answers: answersPart(answers),
    sessions: sessionsPart(),
  };
  const isWide = viewWidth() >= BESIDE;
  return [
    header('Home', about.filter(Boolean).join(', '), newMessage(isPhone())),
    isWide
      ? column('home', null, h('div', { class: 'line top beside' },
        h('div', { class: 'column grow' }, all.waiting, all.answers), h('div', { class: 'column aside' }, all.next, workingPart(), all.sessions)))
      : column('home', WIDEST, all.next, all.waiting, all.answers, all.sessions),
  ];
}

const atLeast = (number) => `${number}${inbox.more ? '+' : ''}`;
const homePart = (key, title, action, ...kids) => h('section', { key, class: 'home-part' },
  h('div', { class: 'line part' }, grow(heading(title)), action), ...kids);
const moreButton = (left, more) => left > 0 && button(`Show ${left} more`, more, { key: 'more' });

// Names the session of something, if there are several.
function whoseSession(id, name) {
  if (sessions().length < 2) return null;
  const mark = markOf(sessions().find((session) => session.id === id));
  return h('p', { class: 'line in-session' }, icon('STACK', 14, mark ? 'guest' : 'plain'),
    word(name, 'small medium'), mark && word(mark, 'small guest whose-mark'));
}

// The agent that waits, or null if it is the Human's own message.
function whoWaits({ kind, item }) {
  if (kind === 'approval') return authorOf(item, messageOf(item));
  if (kind === 'question') return askerOf(item);
  return kind === 'dialog' ? dialogFrom(item) : null;
}

// A card, whose it is, and the way to what the agent did before it asked. The keys
// act on the card that is marked.
function waitsView(entry, first) {
  const { session, session_name: name, what } = entry;
  const who = whoWaits(what);
  const made = waitingCard(entry, first);
  const whose = whoseSession(session, name);
  if (made && who) {
    // There is room beside the buttons of most cards.
    const isBeside = what.kind === 'approval' || (isPermission(entry) && !isPhone());
    made.append(h('div', { key: 'its work', class: `its-work ${isBeside ? `up ${what.kind}` : ''}` }, button('See its work', () => goTo({ session, view: 'Work', who }), {
      icon: 'WRENCH', look: 'bare', small: true, blocked: whyNotGo(session), 'aria-label': `See the work of ${titleOf(who, session)}`, tip: 'V',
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
      grow(h('p', { class: 'note' }, `Other sessions may have more: ${clean(inbox.failure.message)}`)), button('Try again', loadInbox)),
    rolesNow().leading.state === 'starting' && orchestratorCard(rolesNow()),
    !open.length && nothingWaits(),
    h('div', { key: 'cards', class: `home-cards ${isSettling() ? 'settling' : ''}` }, shown.map((entry) => waitsView(entry, first && first.what.item))),
    endedCards(),
    moreButton(open.length - shown.length, () => {
      unfolded.cards += MORE;
      draw();
    }),
    open.some(({ what }) => what.kind === 'approval')
      && note("To stop being asked about messages, set the receiving agent's policy to Auto under Settings. Messages from your other agents then reach it at once, and can start work before you have read them."));
}

function nothingWaits() {
  if (!inbox.items && !inbox.failure) return card({ key: 'none', class: 'awaited' }, faint('Looking in all sessions'));
  return card({ key: 'none' }, line(icon('CHECK_CIRCLE', 20, 'good'), word('Nothing waits for you', 'medium')),
    note('Questions from your agents appear here, and messages between agents that need your approval, from every session.'));
}

function waitingCard({ session, what }, first) {
  const { kind, item, agent, since } = what;
  if (kind === 'approval') return approvalCard(item, item === first, session);
  if (kind === 'question') return questionCard(item, session);
  if (kind === 'dialog') return dialogCard(item, session);
  // Of another session only this much is known.
  return orchestratorCard(session === here.id ? rolesNow() : { leading: { state: 'away', agent, since } }, session);
}

// What waits, in a few words.
function titleOfWaiting({ session, what: { kind, item, agent } }) {
  switch (kind) {
    case 'approval': return `Allow ${writerOf(item, session)} to message ${titleOf(receiverOf(messageOf(item)), session)}?`;
    case 'question': return `${titleOf(askerOf(item), session)} asks you`;
    case 'dialog': return `${dialogTitle(item, session)} ${dialogAsks(askOf(item))}`;
    default: return `The orchestrator ${titleOf(at(agent), session)} is away`;
  }
}

// The oldest of what waits, on one line above the other views of a small screen.
function waitingLine() {
  if (state.view === 'Home') return null;
  const open = blocking().filter(({ what }) => !(what.item && isAnswering(what.item)));
  if (!open.length) return null;
  const [first] = open;
  const place = sessions().length > 1 ? ` · ${first.session_name}` : '';
  const text = `${titleOfWaiting(first)}${place}`;
  return noticeLine('waiting', 'BELL_RINGING', 'warn', text, atLeast(open.length), () => openView('Home'));
}

// A notice on one line that can be pressed as a whole.
const noticeLine = (key, glyph, tone, text, count, open) => h('button', {
  key, type: 'button', class: `notice ${tone} notice-row`, 'aria-label': count ? `${text}, ${count} waiting` : text, onclick: open,
}, icon(glyph, 18, tone), word(text, 'medium grow'), Boolean(count) && h('span', { class: `count ${tone === 'warn' ? 'urgent' : tone}` }, count));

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
  const { session, session_name: name, what: { item } } = entry;
  const who = answererOf(entry);
  const { team, text } = item.event.answer;
  const title = `${titleOf(who, session)} answered you`;
  return homeRow(session, { key: keyOf(entry), name: `${title}, ${name}: ${oneLine(text, 200)}` }, () => {
    markRead([entry], true);
    goTo({ session, view: team ? 'Messages' : 'Work', who: team ? `@${team}` : who });
  }, icon('ROBOT', 18, 'agent'),
  h('span', { class: 'lines grow' },
    h('span', { class: 'line' }, word(title, 'medium grow'), h('span', { class: 'faint' }, when(item.timestamp.millis))),
    h('span', { class: 'small soft two-lines' }, oneLine(text, 240)), whoseSession(session, name)));
}

// A row that leads to a place in a session.
function homeRow(session, options, open, ...kids) {
  const reason = whyNotGo(session);
  return row({
    height: null, bleed: true, ...options, tip: reason || options.tip,
    'aria-disabled': reason ? 'true' : null, 'data-why': reason ? '' : null,
  }, reason ? null : open, ...kids);
}

// Where the Human was last. On a phone one line has to do while something waits.
function continuePart(waiting) {
  const known = here.recent.filter(({ session, who }) => (session === here.id
    ? recipients().includes(who) || (sorted.byName.has(who) && !isRemoved(who)) : sessions().some(({ id }) => id === session)));
  const places = here.left ? [{ session: here.id, view: here.left }, ...known] : known;
  if (!places.length) return null;
  return homePart('continue', 'Continue', null,
    card({ class: 'home-rows' }, places.slice(0, isPhone() && waiting ? 1 : MAX_RECENT).map(continueRow)));
}

function continueRow(place) {
  const { session, view, who } = place;
  const isShown = session === here.id;
  const title = who ? titleOf(who, session) : view;
  const { drafts } = isShown ? talk : here.elsewhere.get(session) || newTalk();
  const about = [
    who && drafts.has(who) && !isEmptyDraft(drafts.get(who)) && 'Draft',
    who && title !== who && who, sessions().length > 1 && sessionCalled(session),
  ].filter(Boolean).join(' · ');
  const [glyph, tone] = who ? isShown || isTeam(who) ? conversationIcon(who) : ['ROBOT', 'plain'] : [VIEWS.find(([name]) => name === view)[1], 'plain'];
  return homeRow(session, { key: `${session} ${who || view}`, name: `Continue with ${title}, ${about}` },
    () => goTo(place), icon(glyph, 18, tone), word(title, 'medium'), faint(about));
}

// Beside what waits: who is at work now in the session that is shown.
function workingPart() {
  const all = machines().filter(({ online }) => online).flatMap((machine) => machine.agents.filter(({ status }) => status === 'working').map((agent) => ({ machine, agent })));
  if (!all.length) return null;
  return homePart('working', 'Working now', all.length > MAX_WORKING && button(`All ${all.length}`, () => openView('Agents'), { look: 'bare', small: true }),
    card({ class: 'home-rows' }, all.slice(0, MAX_WORKING).map(({ machine, agent }) => {
      const to = `${agent.name}@${machine.name}`;
      const about = oneLine(agent.activity, 160) || 'Working';
      return row({ key: to, height: null, bleed: true, name: `${titleOfAgent(agent)}, ${to}, ${about}`, tip: `${to}\n${lasting('Working', agent.since)}` }, () => openAgent(to),
        icon('LIGHTNING', 18, 'accent'), h('span', { class: 'lines grow' }, word(titleOfAgent(agent), 'medium'), h('span', { class: 'small soft cut' }, about)));
    })));
}

function sessionsPart() {
  const all = sessions();
  if (!all.length) return null;
  return homePart('sessions', all.length > 1 ? 'Sessions' : 'Session', null,
    card({ class: 'home-rows' }, all.map(sessionRow)),
    !allAgents().length && explainMissing({}));
}

// Leads to the agents of a session.
function sessionRow(session) {
  const { id, name, waiting, is_shown: isShown } = session;
  const mark = markOf(session);
  const answers = newAnswers().filter((entry) => entry.session === id).length;
  const about = [onlineOf(session), answers && plural(answers, 'new answer', 'new answers')].filter(Boolean).join(' · ');
  return homeRow(id, {
    key: id, selected: isShown && sessions().length > 1, name: [name, mark, about, waiting && `${waiting} waiting`].filter(Boolean).join(', '),
  }, () => goTo({ session: id, view: 'Agents' }),
  icon('STACK', 18, mark ? 'guest' : 'plain'),
  h('span', { class: 'lines grow' },
    h('span', { class: 'line' }, word(name, 'medium'), mark && word(mark, 'small guest whose-mark')), faint(about)),
  waiting > 0 && badge('BELL_RINGING', `${waiting} waiting`, 'warn'));
}
