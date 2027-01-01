// Starts actions and shows what came of them.

// Actions that were sent and not answered yet.
const pending = new Map();
let nextAction = 1;

const LOCKED = 'control.locked';
// It would let more pass without the Human, and the room has no PIN yet.
const NEEDS_PIN = 'change.needs_pin';
const isPending = (matches) => [...pending.values()].some(matches);
// Whether an action is about a room that is not shown.
const isAway = ({ room }) => isElsewhere(room);
// Says so where the result is told. A takeover names its room itself.
const whereDone = (action) => (isAway(action) && !action.kind.startsWith('role-') && action.kind !== 'move' ? ` in ${roomCalled(action.room)}` : '');

// Carries out an action. Its result is shown when it arrives. `again` is for
// one that was refused before unlocking and is not repeated a second time.
// Gives whether it was done.
async function act(action, again) {
  const id = nextAction;
  let isDone = true;
  nextAction += 1;
  pending.set(id, action);
  if (again && action.kind === 'send') markSending(action.to, true);
  draw();
  try {
    const reply = await call(action.path, action.body, action.patience, action.room);
    pending.delete(id);
    succeeded(action, reply);
  } catch (failure) {
    pending.delete(id);
    isDone = false;
    // A secret is never kept to be sent again.
    const repeat = !again && !action.isSecret && !['unlock', 'pin', 'net', 'invite', 'accept', 'create', 'join', 'password', 'default', 'remove', 'exclude'].includes(action.kind);
    if (failure.code === LOCKED && repeat) {
      if (!isAway(action)) state.unlocked = false;
      holdForPin(action);
    } else if (failure.code === NEEDS_PIN && repeat && !isAway(action) && !guest()) openOverlay(pinPrompt('set', [action]));
    else refused(action, failure);
  }
  showEntered();
  if (action.kind === 'leave' && isDone) return leftRoom();
  await load();
  draw();
  return isDone;
}

// Shows why an action did not happen, where the Human is looking.
function refused(action, failure) {
  const { overlay } = state;
  if (action.kind === 'page' && !action.on && failure === OFFLINE) {
    // The server that would have answered is the one that was turned off.
    state.turnedOff = true;
    addDone('The web page is off');
    return;
  }
  if (action.kind === 'net') {
    loadNets();
    if (overlay && overlay.kind === 'net') {
      refuseNet(overlay, action.net.change === 'use' && failure === OFFLINE ? NET_GONE : failure);
      return;
    }
  }
  if (action.kind === 'send') {
    markSending(action.to, false);
    // Uploads do not live forever. Sending them once more is all it takes.
    if (failure.code === 'web.unknown_upload') uploadAgain(draftFor(action.to).files);
  }
  // A sheet that is still open tells it itself, with all that was typed.
  if (['pair', 'task'].includes(action.kind) && overlay && (overlay.kind === 'pair' || overlay === action.sheet)) {
    Object.assign(overlay, { failure, waiting: false });
    return;
  }
  if (action.kind === 'pair') return;
  if (action.kind === 'invite' && overlay && overlay.kind === 'invite') {
    sheets.made.refuseInvite(overlay, failure);
    return;
  }
  if (action.kind === 'accept' && overlay && overlay.kind === 'accept') {
    sheets.made.refuseAccept(overlay, failure);
    return;
  }
  if (overlay && overlay.sent === action) {
    Object.assign(overlay, { failure, waiting: false });
    return;
  }
  if (action.kind === 'change' && failure.code === 'change.outdated') {
    showAgain(action);
    return;
  }
  if (action.refuse) {
    action.refuse(failure);
    return;
  }
  const asked = ['unlock', 'pin'].includes(action.kind) && pinFor(action.room);
  if (asked) {
    refusePin(asked, failure);
    return;
  }
  addProblem(`${failedText(action)}${whereDone(action)}`, failure);
}

function succeeded(action, reply) {
  const { change } = action;
  if (action.kind === 'pair') {
    const { overlay } = state;
    if (overlay && overlay.kind === 'pair') Object.assign(overlay, reply, { failure: null, waiting: false });
    return;
  }
  if (reply && reply.change) {
    changeWaits(action, reply);
    return;
  }
  // Nothing happened yet: the Human hears first what it means.
  if (reply && reply.result === 'warns') {
    action.after(reply);
    return;
  }
  if (state.overlay && state.overlay.sent === action) state.overlay = null;
  if (action.kind === 'create' || action.kind === 'join') Object.assign(here, { entered: reply.room, isNew: action.kind === 'create' });
  if (action.kind === 'change' && action.info) inbox.given.set(idOf(action.info.id), action);
  noteMine(action);
  if (action.kind === 'page') state.turnedOff = !action.on;
  if (action.sheet && state.overlay === action.sheet) state.overlay = null;
  let done = doneText(action, reply);
  if (done) done += whereDone(action);
  if (action.kind === 'send') talk.drafts.delete(action.to);
  if (action.kind === 'answer') talk.notes.delete(action.key);
  if (action.kind === 'dialog') dialogAnswered(action);
  if (action.kind === 'decide') talk.notes.delete(change.message);
  if (action.kind === 'unlock' || action.kind === 'pin') {
    if (!isAway(action)) state.unlocked = action.pin !== 'remove';
    // What was held goes on before the next status.
    if (action.kind === 'pin') state.status.pin_set = action.pin !== 'remove';
    acceptPin(action.room);
  }
  if (action.kind === 'invite') withScript(sheets, ({ showInvitation }) => showInvitation(action.human, reply));
  if (action.kind === 'accept') {
    if (state.overlay && state.overlay.kind === 'accept') state.overlay = null;
    here.entered = reply.room;
  }
  if (action.kind === 'limits' || action.kind === 'space') loadStorage();
  if (action.kind === 'net') {
    if (state.overlay && state.overlay.kind === 'net') state.overlay = null;
    loadNets();
  }
  if (action.kind === 'answer') inbox.given.set(action.key, action);
  if (isAway(action)) {
    if (action.kind === 'decide') inbox.given.set(change.message, change);
  } else if (change) {
    const machine = machineById(change.machine);
    const absent = machine && !machine.online;
    if (absent) done += `. It takes effect when ${machine.name} is back`;
    if (absent || change.change === 'decide') addToOutbox(change);
  }
  if (action.after) action.after(reply);
  if (done) addDone(done, action.open);
}

// Reading an agent's work keeps the page unlocked. So with a PIN it ends after
// this long without the Human, and the page locks as it would by itself.
const UNATTENDED = 10 * MINUTE;
const human = { at: Date.now() };
for (const kind of ['pointerdown', 'keydown', 'wheel']) window.addEventListener(kind, () => { human.at = Date.now(); }, { capture: true, passive: true });
const isUnattended = () => Boolean(state.status && state.status.pin_set) && Date.now() - human.at > UNATTENDED;
function lockUnattended() {
  if (isUnattended() && !isLocked() && isOnline() && !isPending(() => true)) toggleLock();
}

// Asks for the PIN, or forgets that it was given.
function toggleLock() {
  if (!state.status || !state.status.pin_set) return;
  if (isLocked()) openOverlay(pinPrompt('unlock'));
  else {
    // Shown at once. The next status says whether it is true.
    state.unlocked = false;
    draw();
    call('lock', {}).catch((failure) => addProblem('The page was not locked', failure)).then(load);
  }
}
