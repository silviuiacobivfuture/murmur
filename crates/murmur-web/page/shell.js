// The parts around every view: navigation, errors and the status line.

// Below this width the navigation shows only icons.
const NARROW = 820;
const isNarrow = () => innerWidth < NARROW;
// The width that a view has.
const viewWidth = () => innerWidth - (isNarrow() ? 56 : 196) - 26;

function openView(view) {
  if (state.view !== view) trail.push(state.view);
  trail.splice(0, trail.length - 20);
  state.view = view;
  state.menu = null;
  if (view === 'Settings') {
    loadStorage();
    loadNets();
  }
  draw();
}

function waitingIn(view) {
  if (view === 'Approvals') return state.status ? state.status.approvals.length + state.status.questions.length : 0;
  if (view === 'Transfers') return state.transfers.filter((transfer) => !isOver(transfer)).length;
  return 0;
}

function navigation() {
  const narrow = isNarrow();
  const session = state.status && state.status.session;
  return [
    !narrow && h('div', { class: 'session' },
      h('p', { class: 'cut name', 'data-tip': 'Your session' }, session || 'murmur'), connection()),
    h('div', { class: 'views' }, VIEWS.map(([view, glyph], index) => navigationRow(view, glyph, index, narrow))),
    h('div', { class: 'grow' }),
    h('div', { class: 'tools' }, narrow
      ? [
        iconButton('MAGNIFYING_GLASS', 'Go to', () => openOverlay(finder('go')), { tip: `Go to (${COMMAND}+K)` }),
        iconButton('KEYBOARD', 'Keyboard shortcuts', () => openOverlay({ kind: 'help' }), { tip: 'Keyboard shortcuts (F1)' }),
      ]
      : [
        button('Go to', () => openOverlay(finder('go')), { icon: 'MAGNIFYING_GLASS', look: 'bare', tip: `${COMMAND}+K` }),
        button('Shortcuts', () => openOverlay({ kind: 'help' }), { icon: 'KEYBOARD', look: 'bare', tip: 'F1' }),
      ]),
  ];
}

function navigationRow(view, glyph, index, narrow) {
  const count = waitingIn(view);
  const label = count ? `${view}, ${count} waiting` : view;
  const selected = state.view === view;
  const urgent = view === 'Approvals';
  return row({
    key: view, id: `view-${index}`, height: null, selected, name: label,
    tip: `${label} (${COMMAND}+${index + 1})`,
  }, () => openView(view),
  icon(glyph, 18, selected ? 'accent' : 'plain'),
  !narrow && word(view, `medium ${selected ? '' : 'soft'}`),
  !narrow && h('span', { class: 'grow' }),
  count > 0 && h('span', { class: `count ${narrow || urgent ? 'urgent' : ''}` }, narrow ? Math.min(count, 99) : count));
}

function connection() {
  const [glyph, text, tone] = {
    online: ['CHECK_CIRCLE', 'Connected', 'good'],
    connecting: ['HOURGLASS', 'Connecting', 'plain'],
    offline: ['PLUGS', 'Disconnected', 'bad'],
  }[state.connection];
  return h('p', { class: `connection ${tone}` }, icon(glyph, 13, tone), text);
}

// Errors stay above the view, in full, until they are dismissed.
function problems() {
  const boxes = [];
  if (state.connection === 'offline') {
    const title = state.status
      ? 'Disconnected. This is the last known state; unsent text is kept'
      : 'Not connected';
    boxes.push(problemBox(title, state.turnedOff ? TURNED_OFF : state.offline, 'Reconnects by itself',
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

// One quiet line with the last result and anything still going on.
function statusLine() {
  const moving = state.transfers.find((transfer) => !isOver(transfer));
  const uploading = uploadingNow();
  const percent = (share) => `${Math.floor(share * 100)}%`;
  return [
    h('div', { class: 'line grow' }, lastResult()),
    uploading ? faint(`${oneLine(uploading.name, 60)}: ${percent(uploading.share)}`)
      : moving && faint(`${transferTitle(moving)}: ${percent(moving.done / Math.max(moving.total, 1))}`),
    lockButton(),
  ];
}

function lastResult() {
  if (pending.size) return [icon('HOURGLASS', 14), faint('Working on it')];
  const { done } = notices;
  return done
    ? [icon('CHECK', 14, 'good'), word(`${done.text} · ${when(done.at)}`, 'small soft')]
    : faint('Ready');
}

// Whether changes to who has access need the PIN, for sessions that have one.
function lockButton() {
  if (!state.status || !state.status.pin_set) return null;
  return isLocked()
    ? button('Locked', toggleLock, {
      icon: 'LOCK', look: 'bare', small: true,
      tip: `Changing who has access needs the PIN. Click to unlock (${COMMAND}+L)`,
    })
    : button('Unlocked', toggleLock, {
      icon: 'LOCK_OPEN', look: 'bare', small: true,
      tip: `Locks 10 minutes after the last use. Click to lock (${COMMAND}+L)`,
    });
}
