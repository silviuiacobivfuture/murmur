// The ways to the views: a list at the side, or five of them at the bottom where
// the screen is narrow, with the others under More.

const BELOW = ['Home', 'Messages', 'Tasks', 'Agents', 'More'];

// What the navigation shows now, as rows of VIEWS.
const tabs = () => (isNarrow() ? BELOW.map((name) => VIEWS.find(([view]) => view === name) || [name, 'DOTS_THREE_VERTICAL']) : TABS);
// Where a view is in it.
function placeOfView(view) {
  const tab = tabOf(view);
  return isNarrow() && !BELOW.includes(tab) ? 'More' : tab;
}

function waitingIn(name) {
  const view = viewCalled(name);
  if (view === 'Home') return blocking().length + (sharedPart('sharedCount') || 0);
  if (view === 'Messages') return humans().reduce((sum, { chat: of }) => sum + ((of && !of.is_blocked && of.unread) || 0), 0);
  return view === 'Clipboard' ? state.transfers.filter((transfer) => !isOver(transfer)).length + (uploadingNow() ? 1 : 0) : 0;
}

// How much a view has for the Human, what that is, and its colour.
function countOf(view) {
  const waiting = waitingIn(view === 'More' ? 'Clipboard' : view);
  if (view !== 'Home') return [waiting, view === 'Messages' ? 'new' : 'moving', 'news'];
  return waiting ? [waiting, 'waiting', 'urgent'] : [newAnswers().length, 'new', 'news'];
}

// Chooses between the views that share a place in the navigation.
const parts = (tab) => segmented(tab, SHARED.get(tab).map((view) => [view, null, view === tab ? 'Items' : view]), state.view, openView);

function navigation() {
  const rows = h('div', { class: 'views' }, tabs().map(([view, glyph], index) => navigationRow(view, glyph, index)));
  if (isNarrow()) return rows;
  return [
    roomTitle(), rows, h('div', { class: 'grow' }),
    h('div', { class: 'tools' }, lockButton(),
      toolButton('Go to', () => openOverlay(finder('go')), 'MAGNIFYING_GLASS', `${COMMAND}+K`),
      toolButton('Shortcuts', () => openOverlay({ kind: 'help' }), 'KEYBOARD', '?')),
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
  const title = nameOfView(view);
  const label = count ? `${title}, ${count} ${what}` : title;
  const selected = placeOfView(state.view) === view;
  return row({
    key: view, id: `view-${index}`, height: null, selected, name: label, css: !isSmall && BEGINS.has(view) ? { 'margin-top': 'var(--s3)' } : {}, tip: isSmall ? null : `${label}${prefs.letters ? ` (${index + 1})` : ''}`,
  }, () => openTab(view),
  icon(glyph, isSmall ? 24 : 20, selected ? 'accent' : 'plain'), word(title, 'medium'),
  !isSmall && h('span', { class: 'grow' }),
  count > 0 && h('span', { class: `count ${tone}` }, isSmall ? Math.min(count, 99) : count));
}

// The search in the title line, where the navigation has no room for it.
const searchButton = () => iconButton('MAGNIFYING_GLASS', 'Go to', () => openOverlay(finder('go')));

// Below a title: which room it is about, if there are several or it is not one's own.
function whoseLine() {
  const mark = markOf(shownIn(state.status));
  if (!mark && rooms().length < 2) return null;
  return h('p', { key: 'whose', class: 'small soft cut' }, state.view === 'Home' ? null : `In ${state.status.room}`, mark && h('span', { class: 'guest' }, ` ${mark}`));
}

// The views that do not fit at the bottom, and what else belongs to the whole page.
function moreView() {
  const { room } = state.status;
  const away = machines().filter(({ online }) => !online).length;
  const about = {
    Rooms: rooms().length > 1 ? `${room} and ${rooms().length - 1} more` : room,
    Machines: `${plural(machines().length, 'machine', 'machines')}${away ? `, ${away} offline` : ''}`,
    Log: 'What murmur did, and who reaches whom',
    Clipboard: 'What you copied, and files on their way', Settings: 'For this page and for the computer',
  };
  return [
    header('More', '', lockButton(true)),
    column('more', WIDEST, block({ class: 'rows' }, VIEWS.filter(([view]) => !BELOW.includes(view)).map(([view, glyph]) => {
      const [count, what] = countOf(view);
      return row({ key: view, height: null, bleed: true, leads: true, 'data-item': '' }, () => openView(view), icon(glyph, 20),
        h('span', { class: 'lines grow' }, word(nameOfView(view), 'medium'), h('span', { class: 'small soft cut' }, count ? `${count} ${what}` : about[view])));
    }))),
  ];
}
