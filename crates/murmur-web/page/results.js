// Starts actions and shows what came of them.

// Actions that were sent and not answered yet.
const pending = new Map();
let nextAction = 1;

const LOCKED = 'control.locked';
const isPending = (matches) => [...pending.values()].some(matches);
// Whether an action is about a session that is not shown.
const isAway = ({ session }) => isElsewhere(session);
// Says so where the result is told. A takeover names its session itself.
const whereDone = (action) => (isAway(action) && !action.kind.startsWith('role-') ? ` in ${sessionCalled(action.session)}` : '');

// Carries out an action. Its result is shown when it arrives. `again` is for
// one that was refused before unlocking and is not repeated a second time.
async function act(action, again) {
  const id = nextAction;
  nextAction += 1;
  pending.set(id, action);
  if (again && action.kind === 'send') markSending(action.to, true);
  draw();
  try {
    const reply = await call(action.path, action.body, action.patience, action.session);
    pending.delete(id);
    succeeded(action, reply);
  } catch (failure) {
    pending.delete(id);
    // A secret is never kept to be sent again.
    const repeat = !again && !['unlock', 'pin', 'net', 'invite', 'accept'].includes(action.kind);
    if (failure.code === LOCKED && repeat) {
      if (!isAway(action)) state.unlocked = false;
      holdForPin(action);
    } else refused(action, failure);
  }
  showEntered();
  await load();
  draw();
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
  if (action.kind === 'pair') {
    if (overlay && overlay.kind === 'pair') Object.assign(overlay, { failure, waiting: false });
    return;
  }
  if (action.kind === 'invite' && overlay && overlay.kind === 'invite') {
    refuseInvite(overlay, failure);
    return;
  }
  if (action.kind === 'accept' && overlay && overlay.kind === 'accept') {
    refuseAccept(overlay, failure);
    return;
  }
  const asked = ['unlock', 'pin'].includes(action.kind) && pinFor(action.session);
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
  if (action.kind === 'page') state.turnedOff = !action.on;
  let done = `${doneText(action, reply)}${whereDone(action)}`;
  if (action.kind === 'send') talk.drafts.delete(action.to);
  if (action.kind === 'answer') talk.notes.delete(action.key);
  if (action.kind === 'dialog') dialogAnswered(action);
  if (action.kind === 'decide') talk.notes.delete(change.message);
  if (action.kind === 'unlock' || action.kind === 'pin') {
    if (!isAway(action)) state.unlocked = action.pin !== 'remove';
    acceptPin(action.session);
  }
  if (action.kind === 'invite') showInvitation(action.human, reply);
  if (action.kind === 'accept') {
    if (state.overlay && state.overlay.kind === 'accept') state.overlay = null;
    here.entered = reply.session;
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
  addDone(done);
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
