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
        h('div', { class: 'column grow' }, all.waiting, all.answers), h('div', { class: 'column aside' }, all.next, all.sessions)))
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

function waitingPart(open) {
  const shown = open.slice(0, firstCards() + unfolded.cards);
  const first = nextApproval();
  return homePart('waiting', 'Waiting for you', null,
    inbox.failure && isOnline() && h('div', { key: 'failure', class: 'line wraps' }, icon('WARNING', 16, 'warn'),
      grow(h('p', { class: 'note' }, `Other sessions may have more: ${clean(inbox.failure.message)}`)), button('Try again', loadInbox)),
    !open.length && nothingWaits(),
    h('div', { key: 'cards', class: `home-cards ${isSettling() ? 'settling' : ''}` }, shown.map((entry) =>
      h('div', { key: keyOf(entry), class: 'waits' }, whoseSession(entry.session, entry.session_name), waitingCard(entry, first)))),
    moreButton(open.length - shown.length, () => {
      unfolded.cards += MORE;
      draw();
    }),
    open.some(({ what }) => what.kind === 'approval')
      && note("To stop being asked about messages, set the receiving agent's policy to Auto under Settings. Messages from your other agents then reach it at once, and can start work before you have read them."));
}

function nothingWaits() {
  if (!inbox.items && !inbox.failure) return card({ key: 'none' }, faint('Looking in all sessions'));
  return card({ key: 'none' }, line(icon('CHECK_CIRCLE', 20, 'good'), word('Nothing waits for you', 'medium')),
    note('Questions from your agents appear here, and messages between agents that need your approval, from every session.'));
}

function waitingCard({ session, session_name: name, what }, first) {
  const { kind, item, request, agent, since } = what;
  switch (kind) {
    case 'approval': return approvalCard(item, item === first, session);
    case 'question': return questionCard(item, session);
    case 'dialog':
      if (typeof dialogCard === 'function') return dialogCard(item, session);
      return plainCard(titleOfWaiting({ session, what }), item.timestamp.millis, 'Answer it in its terminal.');
    case 'role':
      if (typeof takeoverCard === 'function') return takeoverCard(request, session);
      return plainCard(titleOfWaiting({ session, what }), request.at, `Answer it in murmur on ${request.holder} and ${request.to}.`);
    default:
      if (typeof orchestratorCard === 'function') {
        // Of another session only this much is known.
        const known = session === here.id && state.status.roles;
        return orchestratorCard(known && known.leading.state === 'away' ? known : { leading: { state: 'away', agent, since } }, session);
      }
      return plainCard(titleOfWaiting({ session, what }), since, `It led the work in ${name}. You can wait for it or choose another one.`,
        session !== here.id && button(`Open ${name}`, () => goTo({ session, view: 'Home' }), { look: 'primary', blocked: whyNotGo(session) }));
  }
}

const plainCard = (title, time, text, action) => card({ class: 'approval', 'aria-label': title },
  h('div', { class: 'line top' }, icon('BELL_RINGING', 20, 'warn'), h('p', { class: 'grow strong' }, title),
    h('span', { class: 'faint', 'data-tip': exact(time) }, when(time))), note(text), action && line(action));

// What waits, in a few words.
function titleOfWaiting({ session, what: { kind, item, request, agent } }) {
  switch (kind) {
    case 'approval': return `Allow ${writerOf(item, session)} to message ${titleOf(receiverOf(messageOf(item)), session)}?`;
    case 'question': return `${titleOf(askerOf(item), session)} asks you`;
    case 'dialog': return `${item.event.dialog ? item.event.dialog.from : 'An agent'}@${item.machine} asks you`;
    case 'role': return `Make ${request.to} the ${request.role === 'main' ? 'main machine' : "session's home"}?`;
    default: return `The orchestrator ${titleOf(at(agent), session)} is away`;
  }
}

// The oldest of what waits, on one line above the other views of a phone.
function waitingLine() {
  if (state.view === 'Home') return null;
  const open = blocking().filter(({ what }) => !(what.item && isAnswering(what.item)));
  if (!open.length) return null;
  const [first] = open;
  const place = sessions().length > 1 ? ` · ${first.session_name}` : '';
  const text = `${titleOfWaiting(first)}${place}`;
  return h('button', {
    key: 'waiting', type: 'button', class: 'notice warn waiting-line', 'aria-label': `${text}, ${atLeast(open.length)} waiting. Open Home`,
    onclick: () => openView('Home'),
  }, icon('BELL_RINGING', 18, 'warn'), word(text, 'medium grow'), h('span', { class: 'count urgent' }, atLeast(open.length)));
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
  const { session, session_name: name, what: { item } } = entry;
  const who = answererOf(entry);
  const { team, text } = item.event.answer;
  const title = `${titleOf(who, session)} answered you`;
  return homeRow(session, { key: keyOf(entry), name: `${title}, ${name}: ${oneLine(text, 200)}` }, () => {
    markRead([entry], true);
    goTo({ session, view: 'Messages', who: team ? `@${team}` : who });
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
    ? recipients().includes(who) || sorted.byName.has(who) : sessions().some(({ id }) => id === session)));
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
