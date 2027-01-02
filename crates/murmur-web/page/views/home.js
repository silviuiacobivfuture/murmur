// What the Inbox shares with the other screens: the card of each thing that waits, and
// its title. The Inbox itself is in the folder inbox, and is loaded at once.

const homeView = () => lateView(inboxScript, 'inboxView');
// The Inbox with this one on top, whatever was chosen there before.
function showInInbox(entry) {
  Object.assign(inbox, { at: entry ? keyOf(entry) : null, group: '', from: '', machine: '' });
  if (state.view !== 'Home') openView('Home');
}

// How many more the Human wants to see. `whole` has the messages that are shown in full.
const unfolded = { cards: 0, answers: 0, whole: new Set() };

// The agent that waits, or null if it is the Human's own message.
function whoWaits({ kind, item, change }) {
  if (kind === 'change') return wisherOf(change);
  if (kind === 'approval') return authorOf(item, messageOf(item));
  if (kind === 'question') return askerOf(item);
  return kind === 'dialog' ? dialogFrom(item) : null;
}

const itsWork = (room, who) => button('See its work', () => goTo({ room, view: 'Work', who }), {
  icon: 'WRENCH', look: 'bare', blocked: whyNotGo(room), 'aria-label': `See the work of ${nameIn(who, room)}`, tip: 'V',
});

function waitingCard({ room, what }, first) {
  const { kind, item, agent, since, removed } = what;
  if (kind === 'approval') return approvalCard(item, item === first, room);
  if (kind === 'question') return questionCard(item, room);
  if (kind === 'dialog') return dialogCard(item, room);
  if (kind === 'change') return changeCard(what.change, room);
  if (kind === 'task') return taskCard(what, room);
  if (kind === 'versions') return latePart(inboxScript, 'versionsCard', what.versions, room);
  if (kind === 'context') return latePart(contextScript, 'proposalCard', what.proposal, room);
  if (kind === 'wish') return latePart(shareScript, 'wishCard', what.wish, room);
  if (what.knock || what.asked) return latePart(shareScript, 'netCard', what, room);
  if (what.notice) return latePart(limitsScript, 'noticeCard', what, room);
  // Of another room only this much is known.
  return leadCard(room === here.id ? rolesNow() : { leading: { state: 'away', agent, since, removed } }, room);
}

// What waits, in a few words.
function titleOfWaiting({ room, what }) {
  const { kind, item, agent } = what;
  switch (kind) {
    case 'approval': return `Allow ${writerIn(item, room)} to message ${nameIn(receiverOf(messageOf(item)), room)}?`;
    case 'question': return `${nameIn(askerOf(item), room)} asks you`;
    case 'dialog': return `${nameIn(dialogFrom(item), room)} ${dialogAsks(askOf(item))}`;
    case 'change': return wisherIn(what.change, room);
    case 'task': return taskTitle(what);
    case 'versions': return versionsTitle(what.versions);
    case 'context': return contextTitle(what.proposal);
    case 'knock': return `${clean(what.knock.name)} on your net asks you`;
    case 'net_answer': return 'Somebody on your net answered';
    case 'limit': return `${nameIn(at(what.notice.agent), room)} waits at a limit`;
    case 'rule': return what.notice.ended ? 'A rule ended' : 'A rule ends soon';
    case 'wish': return `${clean(what.wish.person)} asks you for an agent`;
    default: return what.removed ? 'This room has no lead' : `The lead ${nameIn(at(agent), room)} is away`;
  }
}

function contextTitle({ answer, human }) {
  if (answer) return 'Your proposal for a text has an answer';
  return human ? `${clean(human)} proposes a text for one of your agents` : 'One of your agents proposes a text';
}

const openPassword = () => openSettings('password');

// A row that leads to a place in a room.
function homeRow(room, options, open, ...kids) {
  const reason = whyNotGo(room);
  return row({
    height: null, bleed: true, leads: true, ...options, tip: reason || options.tip,
    'aria-disabled': reason ? 'true' : null, 'data-why': reason ? '' : null,
  }, reason ? null : open, ...kids);
}
