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
  const ready = state.phase === 'ready';
  const waiting = ready ? unanswered(state.status).length : 0;
  document.title = waiting ? `(${waiting}) murmur` : 'murmur';
  show(document.getElementById('top'), topBar(ready));
  show(document.getElementById('main'), mainView());
  show(document.getElementById('tabs'), ready && [tab('now', 'Now', waiting), tab('log', 'Log', 0)]);
  drawSheet();
}

function topBar(ready) {
  // Connected to the server, but the server has nothing current to say.
  const old = state.link === 'live' && state.failure;
  const words = {
    live: 'Live',
    connecting: 'Connecting…',
    lost: state.heard ? `Reconnecting. Last heard ${ago(state.heard + state.skew)}` : 'Reconnecting…',
  };
  return [
    h('span', { class: 'brand' }, (ready && state.status.session) || 'murmur'),
    state.phase !== 'unpaired' && !state.code && h('span', { class: `link ${old ? 'lost' : state.link}` }, old ? 'Out of date' : words[state.link]),
  ];
}

function mainView() {
  if (state.phase === 'unpaired' || state.code) return pairView();
  const trouble = state.failure && h('div', { key: 'trouble', class: 'trouble', role: 'alert' },
    failureBox(state.failure),
    h('button', { class: 'plain wide', onclick: retryNow }, 'Try again now'));
  if (state.phase === 'loading') return trouble || h('p', { class: 'opening' }, 'Checking on your machines…');
  const view = state.tab === 'now' ? nowView() : logView();
  // What was last heard stays readable, but is marked as old.
  view.classList.toggle('stale', Boolean(state.failure));
  return [trouble, view];
}

function retryNow() {
  delay = 1000;
  tell('Trying again…');
  reconnect();
}

function tab(name, label, count) {
  return h('button', {
    key: name,
    'aria-current': state.tab === name ? 'page' : null,
    onclick: () => {
      if (state.tab === name) window.scrollTo({ top: 0 });
      state.tab = name;
      window.scrollTo(0, 0);
      if (name === 'log' && (!state.history.loaded || state.history.stale)) loadHistory();
      draw();
    },
  }, label, count > 0 && h('span', { class: 'count' }, count, h('span', { class: 'hidden' }, ' waiting')));
}

window.addEventListener('popstate', (event) => {
  state.sheet = (event.state && event.state.sheet) || null;
  draw();
});
window.addEventListener('hashchange', () => {
  takeCode();
  draw();
});
window.addEventListener('resize', draw);
window.addEventListener('online', () => { if (state.link === 'lost') retryNow(); });
document.addEventListener('visibilitychange', () => {
  if (document.hidden || state.phase === 'unpaired') return;
  if (Date.now() - beat > 20000) reconnect();
  draw();
});

const sheet = document.getElementById('sheet');
sheet.addEventListener('cancel', (event) => {
  event.preventDefault();
  history.back();
});
// A tap outside the content lands on the dialog itself.
sheet.addEventListener('click', (event) => { if (event.target === sheet) history.back(); });

setInterval(() => {
  checkLink();
  if (!document.hidden) draw();
}, 5000);
// A safety net, in case an update was missed.
setInterval(() => { if (!document.hidden && state.phase === 'ready' && state.link === 'live') load(); }, 60000);

if (history.state) history.replaceState(null, '');
takeCode();
draw();
if (!state.code) reconnect();
