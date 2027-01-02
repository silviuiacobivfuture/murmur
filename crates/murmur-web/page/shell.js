// Opening views, rooms and agents, and what is told below every view.

// Below this width the navigation is at the bottom, and a dialog comes from there.
// The style has the same limits.
const NARROW = 900;
// In the layout herdr a view has only the width of its pane.
const pageWidth = () => layout.width || innerWidth;
const isNarrow = () => pageWidth() < NARROW;
// Below this one everything is for a finger.
const PHONE = 600;
const isPhone = () => pageWidth() < PHONE;
// The width that a view has.
const viewWidth = () => Math.min(pageWidth() - (isNarrow() || layout.width ? 32 : 224 + 64), 1360);

function openView(name) {
  const view = viewCalled(name);
  // There a pane takes it.
  if (layout.isOpen && layout.mode) layout.mode.takeView(view);
  if (state.view !== view) {
    trail.push(state.view);
    // It opens at its end again, so nothing further up has to be made.
    talk.shown = STEP;
    talk.fresh = null;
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
  if (view === 'Settings') {
    loadDefaults();
    withScript(lazy, ({ loadRouting }) => loadRouting());
  }
  if (view === 'Router') withScript(lazy, ({ loadRouterTalk }) => loadRouterTalk());
}

// Scripts of their own, which are loaded once somebody opens what is in them:
// Rooms, see `more.rs`, the page of one and what is set for an agent, see
// `inside.rs`, the machines and a terminal of one, see `machines.rs`, a conversation, see
// `chat.rs`, tasks, see `extra.rs`, Plane, see `plane.rs`, starting agents and their
// subagents, see `agents.rs`, what one did, see `work.rs`, the model and the commands of one, see `drive.rs`, the texts for agents, see `context.rs`, and the map of a room
// with moving agents, see `map.rs`. The way of work of the projects is in `flow.rs`, and
// search with the history in `seek.rs`. The password and the machines of the Human are in
// `own.rs`, sounds in `sounds.rs`, the tabs of the settings in `settings.rs`, and the viewer for files in `viewer.rs`. Each puts its parts into `made`, by their names.
// The Inbox is in `inbox.rs`, and rooms shared with others are in `share.rs`, the log in `log.rs`, limits and usage in `limits.rs`, and chats with people in `persons.rs`. Short ways, such as a text for the clipboard, are in `ways.rs`. `style` is there before the parts are shown.
const laterScript = (path, style = null) => ({ path, style, made: null, loading: null, failure: null });
const lazy = laterScript('/more.js');
const sheets = laterScript('/sheets.js');
const roomScript = laterScript('/room.js');
const extra = laterScript('/tasks.js', '/flow.css');
const machinesScript = laterScript('/machines.js', '/machines.css');
const diskScript = laterScript('/disk.js');
const terminalScript = laterScript('/terminal.js', '/machines.css');
const chat = laterScript('/chat.js', '/chat.css');
const agentScript = laterScript('/agents.js');
const workScript = laterScript('/work.js');
const driveScript = laterScript('/drive.js', '/drive.css');
const flowScript = laterScript('/flow.js', '/flow.css');
const planeScript = laterScript('/plane.js');
const inboxScript = laterScript('/inbox.js');
const seekScript = laterScript('/seek.js', '/flow.css');
const contextScript = laterScript('/context.js', '/context.css');
const mapScript = laterScript('/map.js');
const soundScript = laterScript('/sounds.js');
const ownScript = laterScript('/own.js');
const backupScript = laterScript('/backup.js');
const netScript = laterScript('/nets.js');
const settingsScript = laterScript('/settings.js');
const limitsScript = laterScript('/limits.js');
const partsScript = laterScript('/parts.js', '/parts.css');
const logScript = laterScript('/log.js', '/log.css');
const shareScript = laterScript('/share.js', '/share.css');
const personScript = laterScript('/persons.js', '/persons.css');
const ways = laterScript('/ways.js');
const viewerScript = laterScript('/viewer.js', '/viewer.css');
// Shows files, first the one at this place. `more` is for a changed one, see viewer/sheet.js.
const openFiles = (files, at, more) => withScript(chat, () => withScript(viewerScript, ({ open }) => open(files, at, more)));

const loadStyle = (path) => path && !document.getElementById(path) && new Promise((done, failed) => {
  const link = h('link', { id: path, rel: 'stylesheet', href: `${path}${pageVersion()}` });
  link.addEventListener('load', done);
  link.addEventListener('error', () => failed(link.remove()));
  document.head.append(link);
});

function loadScript(script) {
  script.failure = null;
  script.loading ||= Promise.resolve(loadStyle(script.style)).then(() => import(`${script.path}${pageVersion()}`)).catch(() => { script.failure = OFFLINE; }).then(() => {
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

// Asks for one yes for what the other machines and this page may do on a machine. `part`
// (control, starts or ssh) is chosen at the start, and without it all are. What is open
// now comes back afterwards. `then` runs after the yes.
const openPermit = (machine, part = null, then = null) => withScript(machinesScript, ({ permitSheet }) => permitSheet(machine, part && [part], then));

// The text for all agents (`global`), for the shown room (`room`) or for one agent.
const openText = (of, tab) => withScript(contextScript, ({ openContext }) => openContext(of, tab));
// Everything that shows an agent takes files for it, and the agent itself can be taken
// there too: dragged into another room, or with a menu.
// A pane of the layout herdr has a menu of its own, and is not lifted.
const whoUnder = (event) => {
  const found = state.phase === 'ready' && event.target.closest && event.target.closest('[data-drop]');
  return found && !found.hasAttribute('data-pane') ? found : null;
};
// The press that is down now, and whether the map has it. The first press of all comes
// before its script.
const press = { event: null, isTaken: false };
document.addEventListener('pointerdown', (event) => {
  const from = whoUnder(event);
  Object.assign(press, { event, isTaken: false });
  if (!from || !agentAt(from.getAttribute('data-drop'))) return;
  const take = () => {
    if (!mapScript.made || press.event !== event) return;
    press.isTaken = true;
    mapScript.made.pressAgent(event, from);
  };
  if (mapScript.made) take();
  else loadScript(mapScript).then(take);
});
for (const name of ['pointerup', 'pointercancel']) document.addEventListener(name, () => { press.event = null; }, true);
document.addEventListener('contextmenu', (event) => {
  const from = whoUnder(event);
  if (!from) return;
  event.preventDefault();
  const who = from.getAttribute('data-drop');
  // A long press lifts an agent, and has its own way there.
  if (event.pointerType === 'touch' && press.isTaken && agentAt(who)) return;
  press.event = null;
  // A key names no pointer, so the menu opens at what has the focus.
  openTalkMenu(who, { from, at: event.pointerType === '' ? from.getBoundingClientRect() : pointAt(event) });
});
const pointAt = ({ clientX: x, clientY: y }) => ({ left: x, right: x, top: y, bottom: y });
// Moves the agent that has the focus or is open, or asks for one.
function moveAgent() {
  const near = document.activeElement.closest('[data-drop]');
  const who = near ? near.getAttribute('data-drop') : openedWith();
  withScript(mapScript, ({ openMove }) => openMove(who && !isGroup(who) && agentAt(who) ? who : null));
}

// A view of a script, and until it is there, what there is to say.
function lateView(script, name, ...more) {
  const { made, loading: isComing, failure } = script;
  if (made) return made[name](...more);
  if (!isComing && !failure) loadScript(script);
  return failure
    ? failedView('This page was not loaded', failure, () => loadScript(script), button('Back', goBack))
    : waitFor('Opening');
}

// A part of a view that is only there once its script came. It takes no room before.
function latePart(script, name, ...more) {
  if (script.made) return script.made[name](...more);
  if (!script.loading && !script.failure) loadScript(script);
  return null;
}

// A tap in the navigation. Where only one conversation fits, this leads to the
// list of them; the Inbox has the last ones.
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
  if (here.starts) {
    here.starts = false;
    startAgent();
  }
  const who = here.opening;
  if (!who) return;
  here.opening = null;
  // Going back skips the view that was shown meanwhile.
  state.view = trail.pop() || 'Agents';
  openAgent(who);
}

// The sheet for a new agent in any room. That of another one needs its status first.
function startIn(room) {
  if (room === here.id || !room) return startAgent();
  if (whyNotGo(room)) return;
  switchRoom(room);
  here.starts = true;
}

// Why a place in this room cannot be opened now.
const whyNotGo = (room) => (room === here.id ? null : mustStay());

// Opens the page of a machine, or its terminal.
function openMachine(name, view = 'Machine') {
  const machine = machines().find((other) => other.name === name);
  if (machine) state.machine = hex(machine.id);
  openView(machine ? view : 'Machines');
}

// What murmur did, how the machines are (`machines`) or who reaches whom (`reach`).
function openLog(tab = 'events', machine = null) {
  openView('Log');
  withScript(logScript, ({ aim }) => aim(tab, machine));
}

// Opens a place in any room: a view, or with `who` an agent or group.
function goTo({ room, view, who }) {
  if (whyNotGo(room)) return;
  switchRoom(room);
  if (!who) openView(view);
  else if (view === 'Work') openAgent(who);
  else openConversation(who);
}

// Whether one conversation or agent fills the view, so that it needs a way back.
const isAlone = () => Boolean(state.view === 'Rooms' && state.opened) || ['Work', 'Task', 'Plane', 'Guide', 'Text', 'Search', 'Machine', 'Terminal', 'Shared', 'Router', 'Person'].includes(state.view) || (state.view === 'Messages' && !isSplit() && Boolean(talk.selected));

function goBack() {
  if (state.view === 'Messages' && isAlone()) {
    talk.selected = null;
    // It goes back to the list only if it was chosen there.
    if (talk.direct && trail.length) state.view = trail.pop();
  } else if (state.opened) {
    state.opened = false;
    if (state.direct && trail.length) state.view = trail.pop();
  } else if (state.view === 'Work' && work.subagent && !work.direct) work.subagent = null;
  else if (state.view === 'Shared' && shares.open?.agent) shares.open = { key: shares.open.key };
  else {
    if (state.view === 'Work') work.subagent = null;
    state.view = trail.pop() || tabOf(state.view);
  }
  draw();
}

// How far an upload of this page is.
function uploadText() {
  const file = uploadingNow();
  return file && `${oneLine(file.name, 60)}: ${Math.floor(file.share * 100)}%`;
}

const uploadLine = () => uploadText() && line(icon('ARROWS_DOWN_UP', 18, 'accent'), word(uploadText()));

// What came of the last thing that the Human did, for a moment.
function statusLine() {
  const { done } = notices;
  if (done && now() - done.at < SHOWN_DONE) return [icon(done.isNo ? 'PROHIBIT' : 'CHECK', 18, done.isNo ? 'warn' : 'good'), h('p', { class: 'medium' }, done.text), openDone(done)];
  return pending.size > 0 && h('p', { key: 'busy', class: 'line soft awaited' }, icon('HOURGLASS', 18), 'Working on it');
}

// Where the view has a field at its end, the note gets room of its own above it.
const hasNote = () => !state.overlay && Boolean(state.undo || (notices.done && now() - notices.done.at < SHOWN_DONE));
function placeNote() {
  const foot = hasNote() && document.querySelector('.composer:not(.routing), .format-bar');
  if (!foot) return;
  const { style } = document.body;
  style.setProperty('--note', `${(document.getElementById('undo-line') || document.getElementById('status')).offsetHeight + 8}px`);
  style.setProperty('--foot', `${innerHeight - foot.getBoundingClientRect().top + 4}px`);
}

const openDone = ({ open }) => open && button('Open', () => goTo(open), { blocked: whyNotGo(open.room) });

// Whether changes to who has access need the PIN, for rooms that have one.
function lockButton(bareIcon = false) {
  if (!state.status || !state.status.pin_set) return null;
  return isLocked()
    ? button('Locked', toggleLock, {
      icon: 'LOCK', look: 'bare', bareIcon,
      tip: `${isHome() ? 'Changing who has access needs the PIN' : 'What you do in this room needs its PIN'}. Click to unlock (L)`,
    })
    : button('Unlocked', toggleLock, {
      icon: 'LOCK_OPEN', look: 'bare', bareIcon,
      tip: `Locks 10 minutes after the last use. Click to lock (L)`,
    });
}
