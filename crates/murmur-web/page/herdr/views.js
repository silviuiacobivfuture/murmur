// The views of the page inside of a pane. They are the page's own, drawn by `viewParts`,
// so whatever is added to one is here as well. The page knows only one open view. So of
// all panes with a view one is live, and the others keep their place until then.

const live = { pane: null, turn: 0 };

const isEmptyPane = (pane) => !pane.agent && !pane.place;
const isLive = (pane) => Boolean(pane.place) && pane === live.pane;
// Whether the open view can be seen, and is that one.
const isOnScreen = (view) => Boolean(live.pane) && state.view === view;

// What the open view is about, as the page keeps it.
const placeNow = () => ({
  view: state.view, opened: state.opened, direct: state.direct, machine: state.machine,
  talk: talk.selected, isDirect: talk.direct, trail: [...trail], shared: shares.open,
  work: work.agent ? { machine: work.machine, agent: work.agent, tab: work.tab, subagent: work.subagent } : null,
  task: { key: tasksHere().key, project: board.project, part: board.part },
});

function applyPlace({ view, opened = false, direct = false, machine, talk: who = null, isDirect = false, trail: back = [], shared, work: agent, task }) {
  Object.assign(state, { view, opened, direct });
  trail.splice(0, trail.length, ...back);
  if (machine) state.machine = machine;
  if (shared) shares.open = shared;
  if (view === 'Messages') {
    selectConversation(who);
    talk.direct = isDirect;
  }
  if (agent && (agent.machine !== work.machine || agent.agent !== work.agent)) forgetWork();
  if (agent) Object.assign(work, agent, { turn: here.turn });
  if (task) Object.assign(tasksHere(), task, task.key === board.key ? {} : { task: null, sign: '', failure: null });
  loadFor(view);
}

// What of a place is there again after the page was loaded anew. Of a task or a text
// that is its list.
function checkedPlace(kept) {
  if (!kept || typeof kept !== 'object') return null;
  const view = viewCalled(kept.view);
  const { machine, agent, tab } = kept.work || {};
  if (view === 'Work' && [machine, agent, tab].every((one) => typeof one === 'string')) return { view, work: { machine, agent, tab, subagent: null } };
  const found = placesToGo().some(([name]) => name === view) ? view : tabOf(view);
  if (!placesToGo().some(([name]) => name === found)) return null;
  return { view: found, talk: found === view && typeof kept.talk === 'string' ? kept.talk : null };
}

function keepPlace() {
  if (live.pane && live.turn === here.turn) live.pane.place = placeNow();
}

// Opens the view of a pane, or none. Whether that changed anything.
function setLive(pane) {
  if (pane === live.pane && live.turn === here.turn && (pane || state.view === 'Home')) return false;
  keepPlace();
  Object.assign(live, { pane, turn: here.turn });
  applyPlace(pane ? pane.place : { view: 'Home' });
  return true;
}

function dropPlace(pane) {
  if (live.pane === pane) live.pane = null;
  delete pane.place;
}

// Called before every drawing: the view of the pane with the focus is open, or else the
// one that was.
function tendViews() {
  const { wantView } = ui;
  ui.wantView = null;
  if (wantView) takeView(wantView);
  const shown = visiblePanes().filter(({ place }) => place);
  const pane = shown.find(({ id }) => id === tabNow().focus) || shown.find(isLive) || shown[0] || null;
  const isOther = setLive(pane);
  if (!isOther) keepPlace();
  layout.width = pane && widthOf(pane);
  if (pane) fitStyles();
  if (isOther) draw();
}

function widthOf(pane) {
  const area = document.getElementById('hd-area');
  const whole = (area && area.clientWidth) || innerWidth;
  return Math.round(isSingle() ? whole : whole * placesOf(tabNow().root).panes.get(pane.id).w);
}

// The page opens a view: in the pane that shows one, in an empty one, where that view
// already is, or in a new tab.
function takeView(view) {
  if (!state.status && !here.id) {
    ui.wantView = view;
    return;
  }
  const now = paneNow();
  const shown = visiblePanes();
  let pane = isEmptyPane(now) ? now : [now, ...shown.filter(isLive), ...shown].find(({ place }) => place);
  if (!pane) {
    const inTab = ({ root }) => panesOf(root).find(({ place }) => place && tabOf(place.view) === tabOf(view));
    const index = space().tabs.findIndex(inTab);
    if (index >= 0) {
      pane = inTab(space().tabs[index]);
      space().tab = index;
    } else {
      pane = newPane();
      const own = space();
      own.tabs.splice(own.tab + 1, 0, newTabOf(pane));
      own.tab += 1;
    }
  }
  pane.place ||= { view };
  ui.drawer = false;
  const isNew = tabNow().focus !== pane.id || pane !== live.pane;
  tabNow().focus = pane.id;
  if (pane !== live.pane || live.turn !== here.turn) {
    // What the view is about was chosen by who opens it, and the old pane has its place.
    const { view: last, opened = false, direct = false, trail: back = [] } = pane.place;
    Object.assign(live, { pane, turn: here.turn });
    Object.assign(state, { view: last, opened, direct });
    trail.splice(0, trail.length, ...back);
  }
  if (!isNew) return;
  giveKeys();
  shifted();
}

const viewMenu = () => ({ label: 'Views', items: placesToGo().map(([view]) => [countedView(view), () => openTab(view)]) });
function countedView(view) {
  const [count, what] = countOf(view);
  return `${nameOfView(view)}${count ? `, ${count} ${what}` : ''}`;
}

// What a pane with a view is called, with whom it is about.
function titleOfPlace({ view, talk: who, work: agent }) {
  const about = { Messages: who && talkTitle(who), Work: agent && nameIn(currentAddress(agent.machine, { agent: agent.agent, machine: (machineById(agent.machine) || { name: 'gone' }).name })) }[view];
  return about ? `${nameOfView(view)}: ${about}` : nameOfView(view);
}

function pageView(pane) {
  if (!isLive(pane)) {
    return h('div', { key: 'waits', class: 'hd-feed hd-pad' }, h('p', { class: 'ink-head' }, titleOfPlace(pane.place)),
      h('p', { class: 'dim' }, 'One view is open at a time. This one waits here.'),
      line(button('Open it here', () => focusPane(pane.id), { id: `view-${pane.id}` })));
  }
  return h('div', { key: 'view', id: 'hd-view', class: `hd-view ${isSteady() ? '' : 'settling'}`, tabindex: -1 }, viewParts());
}

// The styles of the page look at the width of the window, and here the pane counts. So
// each rule for a narrow window gets a twin for a narrow pane, right behind it. Styles
// that come later get theirs as soon as they are there.
const fitted = new WeakSet();
const ONLY_NARROW = /\(max-width: ([\d.]+px)\)/;
function fitStyles() {
  for (const sheet of document.styleSheets || []) {
    if (fitted.has(sheet)) continue;
    let rules = null;
    try {
      rules = sheet.cssRules;
    } catch {
      // It is not loaded yet.
    }
    if (!rules || !rules.length) continue;
    fitted.add(sheet);
    for (let index = rules.length - 1; index >= 0; index -= 1) {
      const [, width] = (rules[index].media && ONLY_NARROW.exec(rules[index].media.mediaText)) || [];
      if (width) sheet.insertRule(`@container hd-view (max-width: ${width}) { ${[...rules[index].cssRules].map(({ cssText }) => cssText).join(' ')} }`, index + 1);
    }
  }
}
