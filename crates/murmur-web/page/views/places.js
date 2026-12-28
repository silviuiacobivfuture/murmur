// The sessions of this machine: the menu in the navigation, and the list in the
// settings.

const elsewhereName = (count) => (count ? `Choose a session, ${count} waiting in others` : 'Choose a session');

const toggleSessions = () => toggleMenu({
  id: 'sessions', label: 'Sessions', options: sessions().map((session) => [session.id, session.name, summaryOf(session)]),
  current: here.id, choose: switchSession, why: mustStay,
});
const opensSessions = () => ({ id: 'sessions', 'aria-haspopup': 'menu', 'aria-expanded': String(isMenuOpen('sessions')) });

const sessionMenu = (glyph, count) => iconButton(glyph, elsewhereName(count), toggleSessions, opensSessions());

// On a phone the name of the session itself opens the menu.
const sessionButton = (name) => button(name, toggleSessions, {
  icon: 'CARET_UP_DOWN', class: 'session-name', ...opensSessions(), 'aria-label': `${name}. ${elsewhereName(waitingElsewhere())}`,
});

// Names the session at the top of the navigation. With several of them it is a
// menu to choose from.
function sessionTitle() {
  const name = (state.status && state.status.session) || 'murmur';
  const mark = markOf(shownIn(state.status));
  const count = waitingElsewhere();
  return h('div', { class: 'session' },
    sessions().length < 2
      ? h('p', { class: 'cut name', 'data-tip': 'Your session' }, name)
      : line(h('p', { class: 'cut name grow', 'data-tip': name }, name), sessionMenu('CARET_UP_DOWN', count)),
    mark && h('p', { key: 'mark', class: 'small medium guest', 'data-tip': mark }, mark),
    count > 0 && h('div', { key: 'elsewhere', class: 'line' }, badge('BELL_RINGING', `${count} in other sessions`, 'warn')),
    connection());
}

// The same where only icons fit.
function smallSessions() {
  if (sessions().length < 2) return null;
  const count = waitingElsewhere();
  return h('div', { class: 'sessions' }, sessionMenu('STACK', count),
    count > 0 && h('span', { class: 'count urgent' }, Math.min(count, 99)));
}

// Says above a view whose session it is, where the navigation has no room.
function sessionLine() {
  const mark = markOf(shownIn(state.status));
  return mark && h('div', { key: 'whose', class: 'line whose' }, badge('USER', `${state.status.session} ${mark}`, 'guest'));
}

const placeSettings = () => card({ key: 'sessions' },
  sessions().map((session) => [placeLine(session), h('div', { key: `line ${session.id}`, class: 'divider' })]),
  line(acceptButton()),
  note('To create a session or join one of your own, run `murmur session` in a terminal. An agent moves to another session with `/murmur move` in its Claude Code session.'));

function placeLine(session) {
  const mark = markOf(session);
  const agents = session.agents.length ? `Agents here: ${oneLine(session.agents.join(', '), 200)}` : 'No agents of this machine take part';
  return h('div', { key: session.id, class: 'lines place' },
    h('div', { class: 'line' }, icon('STACK', 18),
      grow(word(session.name, 'medium'), mark ? badge('USER', mark, 'guest') : faint('yours')),
      session.waiting > 0 && !session.is_shown && h('span', { class: 'roomy' }, badge('BELL_RINGING', `${session.waiting} waiting`, 'warn')),
      session.is_shown
        ? badge('CHECK', 'Shown', 'good')
        : button('Show', () => switchSession(session.id), {
          'aria-label': `Show the session ${session.name}`, blocked: mustStay(),
        })),
    faint(`${onlineOf(session)} · ${agents}`));
}

// Opens the dialog that uses the code of an invitation.
const acceptButton = () => button('Accept an invitation', () => openWithPin(acceptEdit()), {
  icon: 'SIGN_IN', blocked: blocked(),
});
