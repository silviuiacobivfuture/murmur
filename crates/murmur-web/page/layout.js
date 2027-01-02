// The two layouts of the page: its own, and one that looks and works like herdr,
// a program for many terminals. That one shows the same room. Its code is
// loaded when it is opened, and it has its own address.

const HERDR = '/herdr';
const LAYOUTS = [['murmur', 'HOUSE', 'murmur'], ['herdr', 'STACK', 'herdr']];

const layout = {
  isOpen: false,
  // What draws it and handles its keys, once it is loaded. See herdr/start.js.
  mode: null,
  loading: false,
  failure: null,
  // Colours a text of an agent, in place of plain text.
  ink: null,
  // The view of the page that was open before.
  view: 'Home',
  // How wide the pane is that shows a view, or null without one.
  width: null,
};

// Called once the page starts. The last choice counts, unless an address names it.
function startLayout() {
  if (location.pathname === '/' && prefs.layout === 'herdr') history.replaceState(null, '', HERDR);
  followLayout();
}

// Follows the address, also when the Human goes back. Whether the layout changed.
function followLayout() {
  const isOpen = location.pathname === HERDR;
  if (isOpen === layout.isOpen) return false;
  if (isOpen) layout.view = state.view;
  else {
    if (layout.mode) layout.mode.leave();
    Object.assign(state, { view: layout.view, opened: false });
    Object.assign(layout, { ink: null, width: null });
    trail.length = 0;
    // Its parts and those of the page have nothing in common.
    document.getElementById('main').replaceChildren();
  }
  Object.assign(layout, { isOpen, failure: null });
  Object.assign(state, { overlay: null, menu: null });
  draw();
  return true;
}

function setLayout(name) {
  prefs.layout = name;
  savePrefs();
  const to = name === 'herdr' ? HERDR : '/';
  if (location.pathname !== to) history.pushState(null, '', to);
  guarded = false;
  followLayout();
}

// Browsers keep both as long as the page, so they have to fit it.
function pageVersion() {
  const script = document.querySelector('script[src^="/page.js"]');
  return script ? new URL(script.src, location.href).search : '';
}

async function loadLayout() {
  layout.loading = true;
  try {
    if (!document.getElementById('herdr-style')) {
      document.head.append(h('link', { id: 'herdr-style', rel: 'stylesheet', href: `/herdr.css${pageVersion()}` }));
    }
    // It calls `layoutReady`.
    await import(`/herdr.js${pageVersion()}`);
  } catch {
    layout.failure = OFFLINE;
  }
  layout.loading = false;
  draw();
}

// Nothing of it stays on a device that has no access any more.
function forgetLayout() {
  if (layout.mode) layout.mode.forget();
  try {
    localStorage.removeItem('murmur-herdr');
  } catch {
    // Then nothing was kept either.
  }
}

function layoutReady(mode) {
  layout.mode = mode;
}

// Draws what the other layout has in place of the navigation and the view, if it is open.
// `inside` is whether this device is signed in.
function drawLayout(inside) {
  if (!layout.isOpen || !inside) return false;
  const { mode, loading, failure } = layout;
  document.body.className = mode ? 'herdr' : 'outside';
  if (!mode && !loading && !failure) loadLayout();
  show(document.getElementById('side'));
  if (mode) mode.draw();
  else {
    show(document.getElementById('main'), failure
      ? empty('PLUGS', 'The layout herdr was not loaded', `${failure.message}. Fix: ${failure.fix}.`,
        line(button('Try again', loadLayout, { look: 'primary' }), button('Back to murmur', () => setLayout('murmur'))))
      : waitFor('Opening the layout herdr'));
  }
  return true;
}

// Where the open view is in the page.
const viewArea = () => (layout.isOpen ? '.hd-view' : '#main');
// Whether a pane there already has a line to write to somebody.
const isInLayout = (who) => layout.isOpen && Boolean(layout.mode) && layout.mode.shows(who);

// Shows an agent there, or returns false if that layout is not open.
function openInLayout(who) {
  if (!layout.isOpen || !layout.mode) return false;
  // Of one that left only the messages are there.
  if (state.status && !agentAt(who)) return false;
  layout.mode.open(who);
  return true;
}

const layoutKey = (event) => Boolean(layout.mode) && layout.mode.key(event);
// Whether the back button has something to close or to leave, and that.
const isDeeper = () => (layout.isOpen ? Boolean(layout.mode) && layout.mode.canGoBack() : isAlone() || Boolean(state.opened) || trail.length > 0);
const goHigher = () => (layout.isOpen ? layout.mode.goBack() : goBack());

const layoutChoice = () => h('div', { key: 'layout', class: 'line wraps' }, word('Layout', 'medium'),
  segmented('Layout', LAYOUTS, layout.isOpen ? 'herdr' : 'murmur', setLayout),
  faint('herdr shows several agents side by side'));
