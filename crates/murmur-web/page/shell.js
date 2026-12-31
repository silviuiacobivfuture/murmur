// The parts around every view: navigation, errors and the status line.

// Below this width the navigation shows only icons.
const NARROW = 820;
const isNarrow = () => innerWidth < NARROW;
// Below this one it is at the bottom, with names. The style has the same limit.
const PHONE = 600;
const isPhone = () => innerWidth < PHONE;
// The width that a view has.
const viewWidth = () => Math.min(innerWidth - (isPhone() ? 24 : (isNarrow() ? 60 + 32 : 208 + 48)), 1360);

function openView(name) {
  if (layout.isOpen) setLayout('murmur');
  const view = viewCalled(name);
  if (state.view !== view) {
    trail.push(state.view);
    // It opens at its end again, so nothing further up has to be made.
    talk.shown = STEP;
  }
  trail.splice(0, trail.length - 20);
  Object.assign(state, { view, menu: null, opened: false, direct: false });
  here.left = null;
  lastMark.area = '';
  isWriting = false;
  loadFor(view);
  draw();
}

// The page of a room, at one of its parts if that is named. A second step back
// leads to where it was opened.
function openRoom(id = here.id, part = null) {
  if (whyNotGo(id)) return;
  switchRoom(id);
  const direct = state.view !== 'Rooms';
  openView('Rooms');
  Object.assign(state, { opened: true, direct });
  if (part) jumpLater('room', part);
}
const openPart = (part) => openRoom(here.id, part);

// Reads what a view shows and the status does not have.
function loadFor(view) {
  if (view === 'Rooms') {
    loadStorage();
    loadNets();
    withScript(roomScript, ({ loadTemplates }) => loadTemplates());
  }
  if (['Rooms', 'Settings'].includes(view)) loadDefaults();
  if (view === 'Settings') withScript(lazy, ({ loadRouting }) => loadRouting());
}

// Scripts of their own, which are loaded once somebody opens what is in them:
// Rooms, see `more.rs`, the page of one and what is set for an agent, see
// `inside.rs`, and tasks and Plane, see `extra.rs`. Each puts its parts into
// `made`, by their names.
const laterScript = (path) => ({ path, made: null, loading: null, failure: null });
const lazy = laterScript('/more.js');
const roomScript = laterScript('/room.js');
const extra = laterScript('/tasks.js');

function loadScript(script) {
  script.failure = null;
  script.loading ||= import(`${script.path}${pageVersion()}`).catch(() => { script.failure = OFFLINE; }).then(() => {
    script.loading = null;
    draw();
  });
  return script.loading;
}

// Does something with the parts of a script, or tells that it did not come.
async function withScript(script, then) {
  if (!script.made) await loadScript(script);
  if (script.made) then(script.made);
  else addProblem('The page did not open', script.failure);
}

// A view of a script, and until it is there, what there is to say.
function lateView(script, name, ...more) {
  const { made, loading: isComing, failure } = script;
  if (made) return made[name](...more);
  if (!isComing && !failure) loadScript(script);
  return failure
    ? empty('PLUGS', 'This page was not loaded', `${failure.message}. Fix: ${failure.fix}.`, line(button('Try again', () => loadScript(script), { look: 'primary' }), button('Back', goBack)))
    : waitFor('Opening');
}

// A tap in the navigation. Where only one conversation fits, this leads to the
// list of them; Home has the last ones.
function openTab(view) {
  if (view === 'Messages' && !isSplit()) talk.selected = null;
  openView(view);
}

// Opens an agent: its work, or the messages with it if it has left.
function openAgent(who) {
  if (openInLayout(who)) return;
  if (!state.status) {
    openView('Agents');
    here.opening = who;
    return;
  }
  state.overlay = null;
  if (agentAt(who)) openWork(who);
  else openConversation(who);
}

// What an agent does and how it is set, beside its work.
function openAbout(who) {
  state.overlay = null;
  if (agentAt(who)) openWork(who, 'about');
  else openConversation(who);
}

// Opens the agent that had to wait for the status.
function openWaited() {
  const who = here.opening;
  if (!who) return;
  here.opening = null;
  // Going back skips the view that was shown meanwhile.
  state.view = trail.pop() || 'Agents';
  openAgent(who);
}

// Why a place in this room cannot be opened now.
const whyNotGo = (room) => (room === here.id ? null : mustStay());

// Opens a place in any room: a view, or with `who` an agent or group.
function goTo({ room, view, who }) {
  if (whyNotGo(room)) return;
  switchRoom(room);
  if (!who) openView(view);
  else if (view === 'Work') openAgent(who);
  else openConversation(who);
}

// Whether one conversation or agent fills the view, so that it needs a way back.
const isAlone = () => ['Work', 'Task', 'Plane', 'Guide'].includes(state.view) || (state.view === 'Messages' && !isSplit() && Boolean(talk.selected));

function goBack() {
  if (state.view === 'Messages' && isAlone()) {
    talk.selected = null;
    // It goes back to the list only if it was chosen there.
    if (talk.direct && trail.length) state.view = trail.pop();
  } else if (state.opened) {
    state.opened = false;
    if (state.direct && trail.length) state.view = trail.pop();
  } else state.view = trail.pop() || tabOf(state.view);
  draw();
}

function waitingIn(name) {
  const view = viewCalled(name);
  if (view === 'Home') return blocking().length;
  return view === 'Clipboard' ? state.transfers.filter((transfer) => !isOver(transfer)).length + (uploadingNow() ? 1 : 0) : 0;
}

// How much a view has for the Human, what that is, and its colour.
function countOf(view) {
  const waiting = waitingIn(view);
  if (view !== 'Home') return [waiting, 'moving', 'news'];
  return waiting ? [waiting, 'waiting', 'urgent'] : [newAnswers().length, 'new', 'news'];
}

// Chooses between the views that share a place in the navigation.
const parts = (tab) => segmented(tab, VIEWS.filter(([view]) => tabOf(view) === tab).map(([view, glyph]) => [view, glyph, view]), state.view, openView);

function navigation() {
  const narrow = isNarrow();
  if (isPhone()) return h('div', { class: 'views' }, TABS.map(([view, glyph], index) => navigationRow(view, glyph, index)));
  return [
    narrow ? smallRooms() : roomTitle(),
    h('div', { class: 'views' }, TABS.map(([view, glyph], index) => navigationRow(view, glyph, index))),
    h('div', { class: 'grow' }),
    h('div', { class: 'tools' }, narrow
      ? [
        iconButton('MAGNIFYING_GLASS', 'Go to', () => openOverlay(finder('go')), { tip: `Go to (${COMMAND}+K)` }),
        iconButton('KEYBOARD', 'Keyboard shortcuts', () => openOverlay({ kind: 'help' }), { tip: 'Keyboard shortcuts (?)' }),
      ]
      : [
        toolButton('Go to', () => openOverlay(finder('go')), 'MAGNIFYING_GLASS', `${COMMAND}+K`),
        toolButton('Shortcuts', () => openOverlay({ kind: 'help' }), 'KEYBOARD', '?'),
      ]),
  ];
}

// A button that also shows its key.
function toolButton(name, open, glyph, key) {
  const made = button(name, open, { icon: glyph, look: 'bare' });
  made.append(h('kbd', { 'aria-hidden': 'true' }, key));
  return made;
}

function navigationRow(view, glyph, index) {
  const isSmall = isNarrow();
  const [count, what, tone] = countOf(view);
  const label = count ? `${view}, ${count} ${what}` : view;
  const selected = tabOf(state.view) === view;
  return row({
    key: view, id: `view-${index}`, height: null, selected, name: label,
    tip: `${label} (${prefs.letters ? '' : `${COMMAND}+`}${index + 1})`,
  }, () => openTab(view),
  icon(glyph, isPhone() ? 20 : 18, selected ? 'accent' : 'plain'),
  (!isSmall || isPhone()) && word(view, `medium ${selected ? '' : 'soft'}`),
  !isSmall && h('span', { class: 'grow' }),
  count > 0 && h('span', { class: `count ${tone}` }, isSmall ? Math.min(count, 99) : count));
}

// A phone has the room and the search in the title line.
function phoneHeader(title, about, actions) {
  const { room, pin_set: pinSet } = state.status;
  const whose = markOf(shownIn(state.status));
  return h('header', { class: 'line head' },
    h('div', { class: 'lines grow' }, h('h1', { class: 'cut title' }, title),
      h('div', { class: 'line' }, roomButton(room), servedBy(true),
        whose && word(whose, 'small medium guest whose-mark'), about && faint(`· ${about}`))),
    pinSet && lockButton(true),
    iconButton('MAGNIFYING_GLASS', 'Go to', () => openOverlay(finder('go'))), actions);
}

function connection() {
  const [glyph, text, tone] = {
    online: ['CHECK_CIRCLE', 'Connected', 'good'],
    connecting: ['HOURGLASS', 'Connecting', 'plain'],
    offline: ['PLUGS', 'Disconnected', 'bad'],
  }[state.connection];
  return h('p', { class: `connection ${tone}` }, icon(glyph, 14, tone), text);
}

// Errors stay above the view, in full, until they are dismissed.
function problems() {
  const boxes = [];
  if (state.connection === 'offline') {
    const title = state.status
      ? 'Disconnected. This is the last known state; unsent text is kept'
      : 'Not connected';
    boxes.push(awayNotice() || problemBox(title, state.turnedOff ? TURNED_OFF : state.offline, 'Reconnects by itself',
      button('Try now', retryNow, { small: true })));
  }
  const [first] = notices.problems;
  if (first) {
    const more = notices.problems.length - 1;
    boxes.push(problemBox(first.title, first, more ? `${plural(more, 'problem', 'problems')} more` : '',
      button('Dismiss', dismissProblem, { small: true, tip: `${COMMAND}+D` })));
  }
  return boxes;
}

function problemBox(title, failure, extra, action) {
  const what = `${failure.message}${failure.code ? ` [${failure.code}]` : ''}`;
  const copy = `${title}\n${clean(`${what}\nWhy: ${failure.why}\nFix: ${failure.fix}`)}`;
  const details = [['What', what], ['Why', failure.why], ['Fix', failure.fix]];
  return h('section', { key: `problem ${title}`, class: 'notice bad', 'aria-label': title },
    h('div', { class: 'line notice-line' }, icon('WARNING_CIRCLE', 18, 'bad'),
      grow(h('h2', { class: 'strong' }, title)),
      extra && faint(extra),
      button('Copy', () => copyText(copy, 'Copied the error'), {
        icon: 'COPY', look: 'bare', small: true, tip: 'Copy the full error',
      }), action),
    h('dl', { class: 'details' }, details.map(([name, detail]) =>
      h('div', null, h('dt', null, name), h('dd', null, detail)))));
}

// How far an upload of this page is.
function uploadText() {
  const file = uploadingNow();
  return file && `${oneLine(file.name, 60)}: ${Math.floor(file.share * 100)}%`;
}

// For phones, which have no status line. The count at Clipboard leads here.
const uploadLine = () => isPhone() && uploadText() && line(icon('ARROWS_DOWN_UP', 16, 'accent'), word(uploadText()));

// One quiet line with the last result and anything still going on. A phone shows
// only a result, and only for a moment.
function statusLine() {
  if (isPhone()) {
    const { done } = notices;
    return done && now() - done.at < SHOWN_DONE && [icon('CHECK', 16, 'good'), h('p', { class: 'medium' }, done.text), openDone(done)];
  }
  const moving = state.transfers.find((transfer) => !isOver(transfer));
  const percent = (share) => `${Math.floor(share * 100)}%`;
  return [
    h('div', { class: 'line grow' }, lastResult()),
    uploadText() ? faint(uploadText())
      : moving && faint(`${transferTitle(moving)}: ${percent(moving.done / Math.max(moving.total, 1))}`),
    servedBy(),
    lockButton(),
  ];
}

const openDone = ({ open }) => open && button('Open', () => goTo(open), { look: 'bare', small: true, blocked: whyNotGo(open.room) });

function lastResult() {
  if (pending.size) return [icon('HOURGLASS', 14), faint('Working on it')];
  const { done } = notices;
  return done
    ? [icon('CHECK', 14, 'good'), word(`${done.text} · ${when(done.at)}`, 'small soft'), openDone(done)]
    : faint('Ready');
}

// Whether changes to who has access need the PIN, for rooms that have one.
function lockButton(bareIcon = false) {
  if (!state.status || !state.status.pin_set) return null;
  return isLocked()
    ? button('Locked', toggleLock, {
      icon: 'LOCK', look: 'bare', small: true, bareIcon,
      tip: `${isHome() ? 'Changing who has access needs the PIN' : 'What you do in this room needs its PIN'}. Click to unlock (${COMMAND}+L)`,
    })
    : button('Unlocked', toggleLock, {
      icon: 'LOCK_OPEN', look: 'bare', small: true, bareIcon,
      tip: `Locks 10 minutes after the last use. Click to lock (${COMMAND}+L)`,
    });
}
