// Draws the page and keeps it up to date.

let drawing = false;
function draw() {
  if (drawing) return;
  drawing = true;
  requestAnimationFrame(() => {
    drawing = false;
    render();
  });
}

function render() {
  isDrawing = true;
  try {
    drawPage();
  } finally {
    isDrawing = false;
  }
}

function drawPage() {
  state.view = viewCalled(state.view);
  // It is only for screens that have no room for the others.
  if (state.view === 'More' && !isNarrow()) state.view = 'Home';
  lockUnattended();
  if (state.status) restoreDrafts();
  tendWork();
  if (machinesScript.made) machinesScript.made.tendMachines();
  // Nothing secret stays once Plane's page is left.
  if (planeScript.made && (state.view !== 'Plane' || isUnattended())) planeScript.made.leave();
  if (logScript.made && (state.view !== 'Log' || isUnattended())) logScript.made.leave();
  const inside = state.phase !== 'outside';
  const waiting = inside ? waitingIn('Home') : 0;
  // A page with a way back needs the whole height of a narrow screen.
  const alone = isNarrow() && isAlone();
  document.title = waiting ? `(${waiting}) murmur` : 'murmur';
  const before = noteScroll();
  // Only what is around a view differs there. All that follows is for both.
  if (!drawLayout(inside)) {
    document.body.className = inside ? `${alone ? 'alone' : ''} ${hasNote() ? 'telling' : ''}` : 'outside';
    show(document.getElementById('side'), inside && navigation());
    show(document.getElementById('main'), inside ? [topLine(), warningLine(), ...viewParts(), undoLine()] : welcomeView());
  }
  show(document.getElementById(state.overlay ? 'overlay-note' : 'status'), inside && statusLine());
  show(document.getElementById(state.overlay ? 'status' : 'overlay-note'), false);
  oneStrong();
  fitComposer();
  placeNote();
  keepScroll(before);
  loadPictures();
  drawOverlay();
  drawMenu();
  dropHint();
  giveFocus();
  giveJump();
  if (terminalScript.made) terminalScript.made.tendTerminal();
  if (tip.over && !tip.over.isConnected) hideTip();
  guardBack();
  if (inside) {
    // The layout herdr keeps the place of each of its panes.
    if (layout.isOpen) noteRecent();
    else rememberPlace();
    noteRead();
    noteSeen();
  }
}

// Only the first thing that can be done now looks strong. The others are words, so that
// a view says what comes first. Drawing gives them their look back before this.
function oneStrong() {
  const all = [...document.querySelectorAll(`${viewArea()} .button:is(.primary, .second)`)];
  // Without the PIN nothing else of the view is there.
  const first = all.find(({ id }) => id === 'unlock-part') || all.find((one) => one.getAttribute('aria-disabled') !== 'true' && !one.closest('.waits:not(.top)'));
  for (const one of all) {
    const isQuiet = first && one !== first && one.getAttribute('aria-disabled') !== 'true';
    one.classList.toggle('primary', !isQuiet);
    one.classList.toggle('second', isQuiet);
  }
}

// The open view with what belongs right above it. The layout herdr has it in a pane.
const viewParts = () => [sharedPart('ownerLine'), h('div', { key: state.view, class: 'view' }, currentView())];

function currentView() {
  if (!state.status) {
    return state.connection === 'offline'
      ? awayNotice() || failedView('Not connected', state.turnedOff ? TURNED_OFF : state.offline, retryNow)
      : waitFor('Connecting to the murmur daemon');
  }
  if (!state.status.room) {
    return empty('LAPTOP', 'This machine is not in a room yet',
      'A room connects your machines and their agents. Create one, or join the one of another machine.',
      line(button('Create a room', () => withScript(lazy, ({ roomEdit }) => openOverlay(roomEdit('create'))), { look: 'primary', blocked: whyNotManage() }), button('Join a room', () => withScript(lazy, ({ roomEdit }) => openOverlay(roomEdit('join'))), { blocked: whyNotManage() })),
      acceptButton());
  }
  return VIEWS_DRAWN[state.view]();
}

// Every view there is. Both layouts draw them from here, and a test opens each in both.
const VIEWS_DRAWN = {
    Home: homeView,
    Agents: () => lateView(agentScript, 'overviewView'),
    // Opened by `openAgent`, and not in the navigation.
    Work: () => workView(),
    Tasks: () => lateView(extra, 'list'),
    Task: () => taskView(),
    Text: () => lateView(contextScript, 'contextView'),
    Plane: () => lateView(planeScript, 'view'),
    Search: () => lateView(seekScript, 'view'),
    Router: () => lateView(lazy, 'routerView'),
    Messages: conversationsView,
    Clipboard: () => lateView(chat, 'clipboardView'),
    Transfers: () => lateView(chat, 'transfersView'),
    Settings: settingsView,
    Rooms: () => lateView(lazy, 'roomsView'),
    Machines: () => lateView(machinesScript, 'machinesView'),
    Log: () => lateView(logScript, 'logView'),
    Machine: () => lateView(machinesScript, 'machinePage'),
    Terminal: () => lateView(terminalScript, 'terminalView'),
    More: moreView,
    Guide: () => lateView(lazy, 'guideView'),
    Person: () => lateView(personScript, 'personView'),
    Shared: () => lateView(shareScript, 'sharedView'),
};

// The back button or gesture closes what was opened last. The browser's history
// has one extra entry for it, as long as there is something to go back from.
const trail = [];
let guarded = Boolean(history.state && history.state.guard);
const canGoBack = () => state.phase === 'ready' && Boolean(state.overlay || state.menu || isDeeper());

function guardBack() {
  if (guarded || !canGoBack()) return;
  history.pushState({ guard: true }, '');
  guarded = true;
}

window.addEventListener('popstate', (event) => {
  const was = guarded;
  guarded = Boolean(event.state && event.state.guard);
  if (followLayout()) return;
  // Opening a link to this page here is no way back.
  if (guarded || !was) return;
  if (!canGoBack()) {
    history.back();
    return;
  }
  if (state.overlay) closeOverlay();
  else if (state.menu) closeMenu();
  else goHigher();
});

window.addEventListener('hashchange', () => {
  takeOldCode();
  if (takePass()) reconnect();
  draw();
});
window.addEventListener('resize', draw);
window.addEventListener('online', () => { if (!isOnline()) retryNow(); });
window.addEventListener('beforeunload', (event) => {
  // The browser asks in its own words whether to leave.
  if (state.phase === 'ready' && !places.leaving && (unsentDrafts(true) || contextScript.made?.hasUnsaved() || state.overlay?.isChanged?.() || shareScript.made?.hasTyped())) event.preventDefault();
});
document.addEventListener('keydown', onKey);
document.addEventListener('visibilitychange', () => {
  if (document.hidden || state.phase === 'outside') return;
  if (Date.now() - beat > 20000 || !isOnline()) reconnect();
  draw();
});
isTouch.addEventListener('change', draw);

setInterval(() => {
  checkLink();
  if (!document.hidden) draw();
}, 10000);
// A safety net, in case an update was missed.
setInterval(() => { if (!document.hidden && state.phase === 'ready' && isOnline()) load(); }, 60000);

// A scroll bar takes no room on phones and most Macs, and some elsewhere.
function measureBar() {
  const box = h('div', { class: 'hidden', css: { width: '50px', height: '50px', overflow: 'scroll', 'scrollbar-gutter': 'stable' } });
  document.body.append(box);
  // Browsers that keep room for it say best how much that is.
  if (box.style.scrollbarGutter) box.style.overflow = 'auto';
  document.documentElement.style.setProperty('--bar', `${box.offsetWidth - box.clientWidth}px`);
  box.remove();
}

measureBar();
loadPrefs();
recallTalks();
recallPlace();
recallPlaces();
watchDrag();
takeOldCode();
takePass();
startLayout();
// It comes beside the first answer of the computer.
if (state.view === 'Home') loadScript(inboxScript);
draw();
reconnect();
loadFor(state.view);
